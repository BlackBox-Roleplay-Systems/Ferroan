// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q549's (P4.G26.1) bot create, remove and identity recording against the pin:
//! `fixtures/script-oracle/bot-create-remove-identity.txt`, written by
//! `tools/script-oracle` from a real Phlox engine on the Tranquillity pin with
//! the pin's own `BotManager` and `NPCModule` on the scene, replayed here on the
//! Ferroan frame through the region-start path — the entry the production region
//! start runs and the entry the bridge's part owner serves (D39).
//!
//! # What each side runs
//!
//! The pin's sections run nine LSL bodies over the pin's bot session; these run
//! the same nine bodies over [`crate::bot::BotSession`], through the handlers in
//! [`super::scene_bot_identity`]. The script's own lines are the comparison:
//! every `said` line the recording carries, hex for hex, against what the frame's
//! session says on the sink. The out-of-band lines are the session's own state,
//! read here through the frame's doors — `bot_state` for the record, the region
//! list's own ids for what the session holds, `bot_outfit_names` and
//! [`crate::bot::outfit_key`] for the store — and compared to what the tool read
//! out of the pin's module.
//!
//! # The drawn keys, and the two orders
//!
//! A bot the script creates draws its key (`NPCAvatar.cs` 80's `UUID.Random()`),
//! so the recording cannot carry one and its create sections say
//! `created=nonzero` and compare the lists' elements against the key the call
//! answered. The sections that seed a bot before the run seed it under a **fixed**
//! key through the pin's `RespawnBot`, and this replay seeds the same bots through
//! [`TerrainFrame::create_bot`], which draws: the replay substitutes each drawn
//! key for the recording's literal in the source it runs, and in the expected
//! text it compares, and asserts the substitution moved nothing but the keys —
//! every key struck from both texts leaves the same bytes, so a substitution that
//! also moved a word would fail rather than pass on a coincidence.
//!
//! The pin's two list bodies answer the session's dictionary enumeration —
//! insertion order while nothing is removed, undefined by contract — and
//! Ferroan's session is a hash map, so its handler answers the ids **sorted**. The
//! recording's seeds are inserted in ascending key order for exactly that reason,
//! and the replay maps each recorded seed to the key Ferroan drew for it and
//! sorts the mapped ids before comparing, which is what the two sides have in
//! common: the same bots, the same owner split, and Ferroan's order deterministic.
//! `the_lists_answer_sorted_...` below drives the divergence directly, with the
//! seeds inserted out of order, which is the case the recording cannot carry.
//! `docs/found/Q549.md` records both choices.
//!
//! # The lines this replay does not compare
//!
//! `status` and `on-run-queue` are the pin's own `RuntimeState` dump
//! (`SchedulerHarness.StatusOf`), which no Ferroan reading spells; the replay
//! compares `state` against the session's run state and `queue` against its
//! queue's length. `created-presence` and `seed-presence` are read out of the
//! pin's scene through `GetScenePresence`; the frame has no door that reads an
//! NPC's seat, so the replay carries the two through the record (`bot_state`)
//! and through the name and position answers, which read the seat itself — a
//! record with no seat answers the empty name and the zero vector on both sides
//! (`BotManager.cs` 582-588, 1375-1382).
//!
//! # The rules the recording cannot carry
//!
//! Three are tested beside the replay, on the frame's own doors, each a
//! divergence the pin's sections cannot reach: the sorted list order with seeds
//! inserted out of order; the outfit name bound Ferroan charges at the create and
//! the pin does not (`docs/LIMITS.md`, `region.bot-outfit-name-bytes`,
//! `docs/found/Q515.md`); and the gone host, which the pin answers with a
//! `NullReferenceException` on `m_host.OwnerID` and Ferroan with the zero caller,
//! as every scene read and write does since Q432c (`docs/found/Q549.md`).
//!
//! One more is driven beside them for a reason of stance rather than of
//! divergence: the recording's own config turns the engine's chat throttle off,
//! so its `change-owner` section carries the refusal's shout and no wake, and
//! `the_change_owner_refusal_pauses_with_the_chat_throttle` drives the same call
//! over all three switch states the pin's pair of pause tests takes.
//!
//! `bot-create-remove-identity-*.lsl` are the eleven scripts the recording is of;
//! each section's `script` line ties it to its file by hash, and
//! `bot-create-remove-identity.sha256` covers the recording.

use super::*;
use ferroan_scripting::{RegionNote, SceneAnswer, SceneArgs, SceneValue, SessionId};

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const BOT_CRI_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for the frame's answer and its last note.
const BOT_CRI_WAIT: Duration = Duration::from_secs(60);
const BOT_CRI_TICK: Duration = Duration::from_millis(2);

/// The frozen clock's base, as the notecard and timer replays keep it, nonzero
/// so a wake reads as a number past it.
const BOT_CRI_T0: u64 = 5_000;

/// The ini every section runs on: the stance the recording's own config runs,
/// which is the shipped one with `[InWorldz.Phlox] ChatThrottle = false` — the
/// switch the oracle's config turns off and every section's `chat-throttle off`
/// line records. The replay has to run the same stance: `botChangeOwner`'s
/// `ChatSleep` (`LSLSystemAPI.cs` 258-261) leaves 15 ms under the throttle and
/// nothing without it, and the recording's `change-owner` section carries no
/// wake. `FormatStringThrottle` is not in the section and stays at the pin's
/// default (`throttles.rs` 89-98).
///
/// The `[OSSL]` ceiling is the one section that drives `osOwnerSaveAppearance`
/// needs — the outfit the `create-outfit` section's script then asks the create
/// to take. No `bot*` body calls `OsslCheck` (`LSLSystemAPI.cs` 18558-22470), so
/// the ceiling changes nothing the recording carries.
const BOT_CRI_INI: &str = "[Startup]\nphysics = Jolt\n\
    [InWorldz.Phlox]\nChatThrottle = false\n\
    [OSSL]\nOSFunctionThreatLevel = VeryHigh\n";

/// The part the replay drives, on this row's own id block. The recording names
/// the part's *owner* and never its uuid, so the uuid is this side's.
const BOT_CRI_PART: u128 = 0x549_0001;

/// The ids the recording's sections name (`Sets/BotCreateRemoveIdentity.cs`):
/// the three seeds in insertion order, the prim owner every create and remove
/// section runs as, and the second avatar the two refusing sections run as.
const BOT_CRI_SEED_A: &str = "00000000-0000-0000-0000-000005490a01";
const BOT_CRI_SEED_B: &str = "00000000-0000-0000-0000-000005490a02";
const BOT_CRI_SEED_C: &str = "00000000-0000-0000-0000-000005490a03";
const BOT_CRI_OWNER: &str = "00000000-0000-0000-0000-000005490b01";
const BOT_CRI_OTHER: &str = "00000000-0000-0000-0000-000005490b02";

/// The three recorded seed keys, in the order the `lists` section inserts them
/// and in ascending order, which is the order Ferroan's sorted answer reads in.
const BOT_CRI_SEED_KEYS: [&str; 3] = [BOT_CRI_SEED_A, BOT_CRI_SEED_B, BOT_CRI_SEED_C];

/// The all-zeros key text, `UUID.Zero.ToString()`, which the create's refusals
/// answer (`LSLSystemAPI.cs` 18561) and `botGetOwner` answers for an id the
/// session does not hold (`BotManager.cs` 590-594).
const BOT_CRI_NULL_KEY: &str = "00000000-0000-0000-0000-000000000000";

/// The create's one failure reason, verbatim: `BotManager.cs` 535-539 is the
/// reason the body shouts for every non-null `reason`
/// (`LSLSystemAPI.cs` 18575), behind `ShoutError`'s `"Script error: "` prefix
/// (658-663). The recording carries it in the `create-refused` section's shout
/// line, and the bound test below asserts it for the refusal Ferroan's own bound
/// adds. The other two shout texts the recording carries are asserted there too,
/// hex for hex, so no constant stands for them here.
const BOT_CRI_CAP_REFUSAL: &str =
    "Script error: Failed to create NPC (max NPC limit may be reached)";

/// The recording's sections, in the order the tool runs them.
const BOT_CRI_SECTIONS: [&str; 11] = [
    "empty",
    "module-off",
    "create-plain",
    "create-outfit",
    "create-refused",
    "identity",
    "not-owner-identity",
    "remove-owner",
    "remove-other",
    "change-owner",
    "lists",
];

/// The position every seed stands at, and the two beside it the `lists` section
/// tells its three apart with.
const BOT_CRI_AT: [f32; 3] = [128.5, 129.25, 30.0];
const BOT_CRI_AT_B: [f32; 3] = [130.5, 129.25, 30.0];
const BOT_CRI_AT_C: [f32; 3] = [132.5, 129.25, 30.0];

/// One recorded section: what it ran against, what the run said and left, and
/// the session's state after it.
struct BotCriSection {
    name: String,
    npc_module: bool,
    prim_owner: Uuid,
    seated: Vec<Uuid>,
    seeds: Vec<Uuid>,
    script: String,
    asset: Uuid,
    item: Uuid,
    said: Vec<(i32, Vec<u8>)>,
    wake: String,
    state: String,
    queue: usize,
    session: usize,
    created: bool,
    created_owner: Option<Uuid>,
    created_script_item: Option<Uuid>,
    created_path_scripts: Option<usize>,
    created_name: Option<String>,
    created_pos: Option<String>,
    outfits: Option<(Uuid, Vec<String>)>,
    outfit_key: Option<Uuid>,
}

impl BotCriSection {
    /// The script's source, by the section's own name. The two remove sections
    /// run one script, as the tool's inputs name one file for both.
    fn source(&self) -> &'static str {
        let file = format!("bot-create-remove-identity-{}.lsl", self.name);
        match self.name.as_str() {
            "empty" => include_str!(
                "../../../../../fixtures/script-oracle/bot-create-remove-identity-empty.lsl"
            ),
            "module-off" => include_str!(
                "../../../../../fixtures/script-oracle/bot-create-remove-identity-module-off.lsl"
            ),
            "create-plain" => include_str!(
                "../../../../../fixtures/script-oracle/bot-create-remove-identity-create-plain.lsl"
            ),
            "create-outfit" => include_str!(
                "../../../../../fixtures/script-oracle/bot-create-remove-identity-create-outfit.lsl"
            ),
            "create-refused" => include_str!(
                "../../../../../fixtures/script-oracle/bot-create-remove-identity-create-refused.lsl"
            ),
            "identity" => include_str!(
                "../../../../../fixtures/script-oracle/bot-create-remove-identity-identity.lsl"
            ),
            "not-owner-identity" => include_str!(
                "../../../../../fixtures/script-oracle/bot-create-remove-identity-not-owner-identity.lsl"
            ),
            "remove-owner" | "remove-other" => include_str!(
                "../../../../../fixtures/script-oracle/bot-create-remove-identity-remove-owner.lsl"
            ),
            "change-owner" => include_str!(
                "../../../../../fixtures/script-oracle/bot-create-remove-identity-change-owner.lsl"
            ),
            "lists" => include_str!(
                "../../../../../fixtures/script-oracle/bot-create-remove-identity-lists.lsl"
            ),
            other => panic!("the recording holds no script for {other} (tried {file})"),
        }
    }

    /// The section's wake in milliseconds, as a number the clock can be moved by.
    fn wake_ms(&self) -> u64 {
        if self.wake == "none" {
            return 0;
        }
        self.wake.parse().unwrap_or_else(|error| {
            panic!("the {} section's wake is not a number: {error}", self.name)
        })
    }
}

/// One seed the section runs, as this replay creates it: the three the tool's
/// `RespawnBot` calls pass. The recording does not tie the whole of a seed's spec,
/// and the difference is measured over its 373 lines rather than assumed. The
/// first seed's name is carried by six `said` lines (`name-seed=` in
/// `create-refused`, `name=` in `identity` and `not-owner-identity`,
/// `before-name=` in both remove sections and `after-name=` in `remove-other`),
/// its seat by `identity`'s one `pos=` line — the other three sections answer
/// `<+0,+0,+0>` there because the caller is not its owner, which refuses the seat
/// and not the name (`BotManager.cs` 1375-1382 through 276-282 over 582-588), or
/// the bot is already gone — and its owner by `owner=` in those two sections, so a
/// seed whose name, seat or owner differed would answer a different recorded line
/// and stop the comparison below. The second and third keys are tied to nothing
/// but `lists`' split — `all=` holds all three and `my=` the first two, so the
/// third is the one the prim owner does not hold — and no recorded line reads
/// either one's name or seat, so those four values are setup this replay chooses
/// and no assertion can falsify them. They are carried so the section has three
/// bots to tell apart and two owners to split them by.
fn bot_cri_seed_spec(key: &str) -> (&'static str, &'static str, [f32; 3], Uuid) {
    match key {
        BOT_CRI_SEED_A => ("Test", "Bot", BOT_CRI_AT, uuid(BOT_CRI_OWNER)),
        BOT_CRI_SEED_B => ("Walk", "Bot", BOT_CRI_AT_B, uuid(BOT_CRI_OWNER)),
        BOT_CRI_SEED_C => ("Other", "Bot", BOT_CRI_AT_C, uuid(BOT_CRI_OTHER)),
        other => panic!("the recording names a seed this replay does not know: {other}"),
    }
}

fn uuid(text: &str) -> Uuid {
    Uuid::parse_str(text)
        .unwrap_or_else(|error| panic!("the recording's id is not a uuid: {error}"))
}

/// The recording and every tie it holds: the digest over it, the pin, the section
/// order, and each section's script hash against the file it names.
fn bot_cri_recording() -> Vec<BotCriSection> {
    let text = include_str!("../../../../../fixtures/script-oracle/bot-create-remove-identity.txt");
    let digest =
        include_str!("../../../../../fixtures/script-oracle/bot-create-remove-identity.sha256");
    assert_eq!(
        bot_cri_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );
    let mut sections: Vec<BotCriSection> = Vec::new();
    let mut current: Option<BotCriSection> = None;
    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("pin") => {
                assert_eq!(
                    words.next(),
                    Some(BOT_CRI_PIN),
                    "bot-create-remove-identity.txt is not the recording at the pin"
                );
                assert!(words.next().is_none(), "a pin line has extra words");
            }
            Some("section") => {
                let name = words.next().expect("a section line names its section");
                assert!(
                    BOT_CRI_SECTIONS.contains(&name),
                    "the recording holds an unexpected section {name}"
                );
                assert!(words.next().is_none(), "a section line has extra words");
                if let Some(done) = current.take() {
                    sections.push(done);
                }
                current = Some(BotCriSection {
                    name: name.to_owned(),
                    npc_module: true,
                    prim_owner: Uuid::nil(),
                    seated: Vec::new(),
                    seeds: Vec::new(),
                    script: String::new(),
                    asset: Uuid::nil(),
                    item: Uuid::nil(),
                    said: Vec::new(),
                    wake: String::new(),
                    state: String::new(),
                    queue: 0,
                    session: 0,
                    created: false,
                    created_owner: None,
                    created_script_item: None,
                    created_path_scripts: None,
                    created_name: None,
                    created_pos: None,
                    outfits: None,
                    outfit_key: None,
                });
            }
            Some("chat-throttle") => {
                let value = words.next().expect("a bare chat-throttle line");
                assert!(
                    words.next().is_none(),
                    "a chat-throttle line has extra words"
                );
                assert_eq!(
                    value, "off",
                    "the recording's stance is not the one this replay runs"
                );
            }
            Some("engine") => {
                let value = words.next().expect("an engine line carries a name");
                assert!(words.next().is_none(), "an engine line has extra words");
                assert_eq!(
                    value, "InWorldz.Phlox",
                    "the recording ran on {value}, and these markers bind the Phlox engine"
                );
            }
            Some("bot-manager") => {
                let value = words.next().expect("a bot-manager line carries yes or no");
                assert!(words.next().is_none(), "a bot-manager line has extra words");
                assert_eq!(
                    value, "yes",
                    "the recording ran without the bot manager the create path needs"
                );
            }
            Some("npc-module") => {
                let value = words.next().expect("a bare npc-module line");
                assert!(words.next().is_none(), "an npc-module line has extra words");
                let section = current.as_mut().expect("a section line comes first");
                section.npc_module = match value {
                    "yes" => true,
                    "no" => false,
                    other => panic!("the npc-module line says {other}"),
                };
            }
            Some("prim-owner") => {
                let value = words.next().expect("a prim-owner line carries an id");
                assert!(words.next().is_none(), "a prim-owner line has extra words");
                current
                    .as_mut()
                    .expect("a section line comes first")
                    .prim_owner = uuid(value);
            }
            Some("seated") => {
                let value = words.next().expect("a seated line carries its list");
                assert!(words.next().is_none(), "a seated line has extra words");
                current.as_mut().expect("a section line comes first").seated = bot_cri_ids(value);
            }
            Some("seeds") => {
                let value = words.next().expect("a seeds line carries its list");
                assert!(words.next().is_none(), "a seeds line has extra words");
                current.as_mut().expect("a section line comes first").seeds = bot_cri_ids(value);
            }
            Some("script") => {
                let hash = words.next().expect("a script line carries a hash");
                assert!(words.next().is_none(), "a script line has extra words");
                current.as_mut().expect("a section line comes first").script = hash.to_owned();
            }
            Some("asset") => {
                let value = words.next().expect("an asset line carries an id");
                assert!(words.next().is_none(), "an asset line has extra words");
                current.as_mut().expect("a section line comes first").asset = uuid(value);
            }
            Some("item") => {
                let value = words.next().expect("an item line carries an id");
                assert!(words.next().is_none(), "an item line has extra words");
                current.as_mut().expect("a section line comes first").item = uuid(value);
            }
            Some("said") => {
                let channel = words.next().expect("a said line carries a channel");
                let hex = words.next().expect("a said line carries its bytes");
                assert!(words.next().is_none(), "a said line has extra words");
                current
                    .as_mut()
                    .expect("a section line comes first")
                    .said
                    .push((
                        channel.parse().expect("a said channel is a number"),
                        bot_cri_unhex(hex),
                    ));
            }
            Some("wake") => {
                let value = words.next().expect("a wake line carries a number");
                assert!(words.next().is_none(), "a wake line has extra words");
                current.as_mut().expect("a section line comes first").wake = value.to_owned();
            }
            Some("state") => {
                let value = words.next().expect("a state line carries a state");
                assert!(words.next().is_none(), "a state line has extra words");
                current.as_mut().expect("a section line comes first").state = value.to_owned();
            }
            Some("queue") => {
                let value = words.next().expect("a queue line carries a count");
                assert!(words.next().is_none(), "a queue line has extra words");
                current.as_mut().expect("a section line comes first").queue =
                    value.parse().expect("a queue count is a number");
            }
            Some("session") => {
                let value = words.next().expect("a session line carries a count");
                assert!(words.next().is_none(), "a session line has extra words");
                current
                    .as_mut()
                    .expect("a section line comes first")
                    .session = value.parse().expect("a session count is a number");
            }
            Some("created") => {
                let value = words.next().expect("a created line carries yes or no");
                assert!(words.next().is_none(), "a created line has extra words");
                let section = current.as_mut().expect("a section line comes first");
                section.created = match value {
                    "yes" => true,
                    "no" => false,
                    other => panic!("the created line says {other}"),
                };
            }
            Some("created-owner") => {
                let value = words
                    .next()
                    .expect("a created-owner line carries an id or none");
                assert!(
                    words.next().is_none(),
                    "a created-owner line has extra words"
                );
                current
                    .as_mut()
                    .expect("a section line comes first")
                    .created_owner = bot_cri_optional_id(value);
            }
            Some("created-script-item") => {
                let value = words.next().expect("the line carries an id or none");
                assert!(words.next().is_none(), "the line has extra words");
                current
                    .as_mut()
                    .expect("a section line comes first")
                    .created_script_item = bot_cri_optional_id(value);
            }
            Some("created-path-scripts") => {
                let value = words.next().expect("the line carries a count or none");
                assert!(words.next().is_none(), "the line has extra words");
                current
                    .as_mut()
                    .expect("a section line comes first")
                    .created_path_scripts = if value == "none" {
                    None
                } else {
                    Some(value.parse().expect("a path-script count is a number"))
                };
            }
            Some("created-name") => {
                // The rest of the line and not one word: a bot's name is its
                // first and last name joined by a space (`NPCAvatar.cs`
                // 597-599), so `Test Bot` is one field of two words.
                let rest = line
                    .strip_prefix("created-name ")
                    .expect("a created-name line carries its text");
                assert_ne!(rest, "", "a created-name line carries no text");
                current
                    .as_mut()
                    .expect("a section line comes first")
                    .created_name = if rest == "none" {
                    None
                } else {
                    Some(rest.to_owned())
                };
            }
            Some("created-pos") => {
                let rest = line
                    .strip_prefix("created-pos ")
                    .expect("a created-pos line carries its text");
                assert_ne!(rest, "", "a created-pos line carries no text");
                current
                    .as_mut()
                    .expect("a section line comes first")
                    .created_pos = if rest == "none" {
                    None
                } else {
                    Some(rest.to_owned())
                };
            }
            Some("outfits") => {
                // The owner and then the rest of the line: an outfit name may
                // carry a space, so the names are taken whole and split on the
                // comma between them rather than read as one word.
                let rest = line
                    .strip_prefix("outfits ")
                    .expect("an outfits line carries its owner");
                let (owner, names) = rest
                    .split_once(' ')
                    .unwrap_or_else(|| panic!("an outfits line carries no names: {line}"));
                let list = if names == "none" {
                    Vec::new()
                } else {
                    names.split(',').map(str::to_owned).collect()
                };
                current
                    .as_mut()
                    .expect("a section line comes first")
                    .outfits = Some((uuid(owner), list));
            }
            Some("outfit-key") => {
                let value = words
                    .next()
                    .expect("an outfit-key line carries an id or none");
                assert!(words.next().is_none(), "an outfit-key line has extra words");
                current
                    .as_mut()
                    .expect("a section line comes first")
                    .outfit_key = if value == "none" {
                    None
                } else {
                    Some(uuid(value))
                };
            }
            // Lines this replay does not compare, and why the file's header says:
            // the pin's own `RuntimeState` dump, the queue the pin's run queue
            // left, and the two presence readings no frame door answers.
            Some("status")
            | Some("on-run-queue")
            | Some("seed-presence")
            | Some("created-presence") => {}
            Some(other) => panic!("unknown header line in bot-create-remove-identity.txt: {other}"),
            None => panic!("the recording holds an empty line"),
        }
    }
    if let Some(done) = current {
        sections.push(done);
    }
    assert_eq!(
        sections.len(),
        BOT_CRI_SECTIONS.len(),
        "the recording holds {} sections, not {}",
        sections.len(),
        BOT_CRI_SECTIONS.len()
    );
    for (index, name) in BOT_CRI_SECTIONS.iter().enumerate() {
        assert_eq!(
            sections[index].name.as_str(),
            *name,
            "the recording's sections are not in the order the tool runs them"
        );
    }
    sections
}

/// The comma-separated ids of a `seated` or `seeds` line, and `none` as empty.
fn bot_cri_ids(value: &str) -> Vec<Uuid> {
    if value == "none" {
        Vec::new()
    } else {
        value.split(',').map(uuid).collect()
    }
}

/// One optional id: `none` as `None`.
fn bot_cri_optional_id(value: &str) -> Option<Uuid> {
    if value == "none" {
        None
    } else {
        Some(uuid(value))
    }
}

fn bot_cri_unhex(hex: &str) -> Vec<u8> {
    assert!(hex.len().is_multiple_of(2), "a hex string has a half byte");
    (0..hex.len() / 2)
        .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).expect("a hex pair is hex"))
        .collect()
}

fn bot_cri_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

// ── The frame, the seats and the seeds ───────────────────────────────────────

/// One section's frame: the part its script runs on, owned by the section's own
/// caller, holding the item its `item` line names, and the section's own `[NPC]`
/// stance — the shipped one, the module off, or the cap at one.
fn bot_cri_frame(section: &BotCriSection) -> TerrainFrame {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(BOT_CRI_PART);
    part.owner_id = section.prim_owner;
    part.name = "BotCri".to_owned();
    part.group_position = BOT_CRI_AT;
    let mut row = crate::xml::blank_item(1);
    row.item_id = section.item;
    row.inv_type = INV_TYPE_LSL;
    row.running = true;
    part.items.push(row);

    let frame = TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![part],
        }]),
        None,
        crate::PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        ferroan_config::Config::parse(BOT_CRI_INI).expect("the ini parses"),
    )
    .expect("the frame opens");

    let config = match section.name.as_str() {
        "module-off" => crate::npc::NpcModuleConfig::disabled(),
        "create-refused" => crate::npc::NpcModuleConfig {
            max_npcs_per_scene: 1,
            ..Default::default()
        },
        _ => crate::npc::NpcModuleConfig::default(),
    };
    // The recorded stance is the run's and not a spelling the parser drops: the
    // one section whose `npc-module` line says `no` is the one that runs the
    // disabled config and the other ten say `yes` and run an enabled one, so a
    // recording that flipped a line fails here instead of replaying green on the
    // config its section name happens to pick. The cap is not the stance and is
    // not compared: `create-refused` records `yes` and runs the enabled config
    // at the cap of 1 that section's refusal needs.
    let recorded = if section.npc_module { "yes" } else { "no" };
    let held = if config.enabled {
        "enabled"
    } else {
        "disabled"
    };
    assert_eq!(
        section.npc_module, config.enabled,
        "section {} records `npc-module {recorded}` and the frame holds a {held} module",
        section.name,
    );
    frame
        .set_npc_config(config)
        .expect("the frame is running")
        .blocking_wait()
        .expect("the config installed");
    frame
}

/// Seat one avatar on the frame as a root agent, the presence the pin's
/// `SceneHelpers.AddScenePresence` gives: the attach, the login pose and the
/// arrival, in the order Q515's replay runs them for the same three steps.
fn bot_cri_seat(frame: &TerrainFrame, agent: Uuid) {
    let feed = frame.new_feed();
    let link = ViewerLink {
        feed: Arc::clone(&feed),
        seeds_sent: Arc::new(AtomicBool::new(false)),
        circuit_open: Arc::new(AtomicBool::new(true)),
        look: Arc::new(AvatarLook {
            outfit: Default::default(),
            first_name: "testfirstname".to_owned(),
            last_name: "testlastname".to_owned(),
            title: String::new(),
            visual_params: Vec::new(),
            texture: Vec::new(),
            height: 1.8,
            hover: 0.0,
        }),
        teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
        rights: DeleteRights::default(),
        god: crate::GodController::default(),
    };
    frame
        .attach(agent, link)
        .expect("the frame is running")
        .blocking_wait()
        .expect("the circuit attached");
    login(frame, agent, pose_at(BOT_CRI_AT));
    frame
        .arrive(agent, pose_at(BOT_CRI_AT), [1.0, 0.0, 0.0])
        .expect("the frame is running")
        .blocking_wait()
        .expect("the arrival landed");
}

/// Seed one bot through the frame's own create door and answer the key it drew.
/// The pin seeds through `RespawnBot`, the one public door that passes a
/// caller-chosen agent id; [`TerrainFrame::create_bot`] is the door for the same
/// two statements — `CreateBotIn`'s NPC (532-533) and the record (541-550) — and
/// carries no agent id, so the key is the module's own and the replay substitutes
/// it for the recording's literal.
fn bot_cri_seed(frame: &TerrainFrame, owner: Uuid, first: &str, last: &str, at: [f32; 3]) -> Uuid {
    let bot = frame
        .create_bot(crate::bot::BotCreate {
            first_name: first.to_owned(),
            last_name: last.to_owned(),
            position: at,
            outfit_name: String::new(),
            script_item: Uuid::nil(),
            owner,
            owned: true,
            sense_as_agent: true,
            bot_door: false,
        })
        .expect("the frame is running")
        .blocking_wait()
        .expect("the frame answered the create")
        .unwrap_or_else(|| panic!("the frame created no bot for the seed"));
    assert_ne!(bot, Uuid::nil(), "the frame drew the zero id for the seed");
    bot
}

/// One scene call on the frame's request channel — the bridge's own shape — and
/// the answer the frame's loop gave. `item` is the section's item, so a handler
/// that reads `m_itemID` reads the key the recording names.
fn bot_cri_scene_call(
    frame: &TerrainFrame,
    func: i32,
    owner: SceneOwner,
    args: SceneArgs,
    item: Uuid,
) -> SceneAnswer {
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene {
            call: SceneCall {
                func,
                session: SessionId::Item(item),
                owner,
                item: Some(item),
                args,
            },
            reply: tx,
        })
        .expect("the frame is running");
    rx.recv_timeout(BOT_CRI_WAIT)
        .expect("the frame did not answer")
}

// ── The run ──────────────────────────────────────────────────────────────────

/// One session's drive, as the notecard and timer replays keep it: the thread's
/// frozen clock, the sink's notes, and what the session has said so far.
struct BotCriRun {
    thread: Arc<ScriptThread>,
    notes: Receiver<RegionNote>,
    item: Uuid,
    now: u64,
    says: Vec<(i32, Vec<u8>)>,
    /// The events the drive reported, each with the flag its note carries —
    /// whether its handler ran to completion or the pin dropped the event without
    /// running it (`thread.rs` 441-449) — in the pin's order, as the notecard
    /// replay keeps them: the recording carries no event trace, and this is the
    /// one thing the notes say that the nine bodies' own behavior pins.
    ran: Vec<(String, bool)>,
}

impl BotCriRun {
    fn pump(&mut self) {
        let report = self
            .thread
            .set_region_clock(Some(self.now))
            .expect("the pump runs");
        assert!(!report.capped, "the drain hit a cap");
    }

    fn step_to(&mut self, now: u64) {
        self.now = now;
        self.pump();
    }

    fn drain(&mut self) {
        while let Ok(note) = self.notes.try_recv() {
            match note {
                RegionNote::Says(says) => {
                    for say in says {
                        self.says.push((say.channel, say.message.to_vec()));
                    }
                }
                // The drive's event completions. The region's delivery ignores
                // these notes and a verification harness collects them, so the
                // replay keeps the names and the flag each one carries, and
                // `bot_cri_compare` holds them to the one event a script's own
                // state entry is, run to completion: none of the nine bodies
                // posts an event of its own, and `bot_update` is P5.47b's, which
                // nothing fires yet.
                RegionNote::Ran(ran) => {
                    for (event, ran_or_dropped) in ran {
                        self.ran.push((format!("{event}"), ran_or_dropped));
                    }
                }
                other => panic!("the session handed {other:?}"),
            }
        }
    }

    /// Pump and drain until the session has said `want` lines, or the wait passes.
    fn wait_says(&mut self, want: usize) {
        let deadline = Instant::now() + BOT_CRI_WAIT;
        loop {
            self.drain();
            if self.says.len() >= want {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "the session said {} of {} lines: {:?}",
                self.says.len(),
                want,
                self.says
            );
            self.pump();
            std::thread::sleep(BOT_CRI_TICK);
        }
    }
}

/// Start one section's script on the thread's frozen clock and answer the
/// outcome, the drive and the drawn keys' substitutions.
fn bot_cri_start(
    frame: &TerrainFrame,
    section: &BotCriSection,
    source: &str,
) -> (RegionScriptOutcome, BotCriRun) {
    let thread = frame
        .script_thread_handle()
        .expect("the frame is running")
        .blocking_wait()
        .expect("the thread answers")
        .expect("the frame started a script thread");
    // The clock freezes before the start and not after it, as the notecard
    // replay's `Run::open` does: a start that ran on the thread's own clock would
    // measure its pause against a now the test never reads back.
    thread
        .set_region_clock(Some(BOT_CRI_T0))
        .expect("the clock freezes");
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(
            RegionScriptItem {
                item_id: section.item,
                part_id: Uuid::from_u128(BOT_CRI_PART),
                asset_id: section.asset,
            },
            source.as_bytes(),
            true,
            sink,
            shipped_layout(),
        )
        .expect("the frame is running")
        .blocking_wait()
        .expect("the start answered");
    let run = BotCriRun {
        thread,
        notes: rx,
        item: section.item,
        now: BOT_CRI_T0,
        says: Vec::new(),
        ran: Vec::new(),
    };
    (outcome, run)
}

// ── The comparison ───────────────────────────────────────────────────────────

/// The recorded text with each drawn key in place of the seed literal it stands
/// for, and the assertion that makes the claim a checked one: the two texts differ
/// in the keys and nowhere else, so every key struck from both leaves the same
/// bytes and a substitution that also moved a word fails here rather than passing
/// on a coincidence.
fn bot_cri_substitute(recorded: &str, drawn: &[Uuid]) -> String {
    let mut ran = recorded.to_owned();
    for (index, key) in drawn.iter().enumerate() {
        let text = key.to_string();
        let before = ran.matches(BOT_CRI_SEED_KEYS[index]).count();
        ran = ran.replace(BOT_CRI_SEED_KEYS[index], &text);
        assert_eq!(
            ran.matches(&text).count(),
            before,
            "the substitution changed the number of {} keys the text names",
            BOT_CRI_SEED_KEYS[index]
        );
    }
    let strip = |text: &str| -> String {
        let mut out = text.to_owned();
        for (index, key) in drawn.iter().enumerate() {
            out = out.replace(BOT_CRI_SEED_KEYS[index], "\u{0}");
            out = out.replace(&key.to_string(), "\u{0}");
        }
        out
    };
    assert_eq!(
        strip(&ran),
        strip(recorded),
        "the substitution moved something other than the seed keys"
    );
    ran
}

/// The expected text of one recorded `said` line: the seed keys mapped to the
/// keys Ferroan drew, and — for the four lines that carry a list — the mapped ids
/// sorted, which is the order this row's handler answers and the only order the
/// two sides share (the module doc records why).
fn bot_cri_expected_line(bytes: &[u8], drawn: &[Uuid]) -> Vec<u8> {
    let text = String::from_utf8_lossy(bytes).into_owned();
    let Some((tag, value)) = text.split_once('=') else {
        return bot_cri_substitute(&text, drawn).into_bytes();
    };
    let is_list = matches!(tag, "all" | "my" | "after-all" | "after-my");
    if !is_list {
        return bot_cri_substitute(&text, drawn).into_bytes();
    }
    let mut ids: Vec<String> = Vec::new();
    for element in value.split(',') {
        if element.is_empty() {
            continue;
        }
        let index = BOT_CRI_SEED_KEYS
            .iter()
            .position(|key| *key == element)
            .unwrap_or_else(|| {
                panic!("the list line names an id that is not a recorded seed: {element}")
            });
        ids.push(drawn[index].to_string());
    }
    ids.sort();
    format!("{tag}={}", ids.join(",")).into_bytes()
}

/// One section's whole comparison: the pause the call left, every line the
/// session said, and the session's own state after the run.
fn bot_cri_compare(
    section: &BotCriSection,
    drawn: &[Uuid],
    outcome: &RegionScriptOutcome,
    run: &mut BotCriRun,
) {
    let name = section.name.as_str();

    // The start's answer: the section ran, and it left the pause the pin's
    // deferred return puts on the clock — 2000 for the create, 1000 for the
    // remove, and none for the seven bodies that answer inline.
    let wake = section.wake_ms();
    match outcome {
        RegionScriptOutcome::Started { sleep, .. } => {
            assert!(
                (*sleep - wake as f32 / 1000.0).abs() < 1e-6,
                "{name}: the park is {sleep} s, not the {} ms the pin's SysReturn leaves",
                section.wake
            );
        }
        other => panic!("{name}: the section did not start: {other:?}"),
    }

    // Past the pause the script runs on, on a frozen clock the test moves by hand
    // as the notecard replay moves it.
    if wake > 0 {
        run.step_to(BOT_CRI_T0 + wake + 1);
    }
    run.wait_says(section.said.len());
    run.drain();

    // Every line, in order, hex for hex.
    let got = run.says.clone();
    assert_eq!(
        got.len(),
        section.said.len(),
        "{name}: the session said {} lines, the recording carries {}",
        got.len(),
        section.said.len()
    );
    for (index, ((channel, bytes), (want_channel, want))) in
        got.iter().zip(section.said.iter()).enumerate()
    {
        assert_eq!(
            *channel, *want_channel,
            "{name}: line {index} is on channel {channel}, the recording carries {want_channel}"
        );
        assert_eq!(
            bytes,
            &bot_cri_expected_line(want, drawn),
            "{name}: line {index} is not the recording's"
        );
    }

    // The run state and the queue the recording left.
    let state = run
        .thread
        .session_state(run.item)
        .expect("the state reads")
        .expect("the session is held");
    assert_eq!(
        state.runstate.name(),
        section.state,
        "{name}: the session did not rest in the state the recording carries"
    );
    assert_eq!(
        state.queue.len(),
        section.queue,
        "{name}: the session left {} queued events, the recording carries {}",
        state.queue.len(),
        section.queue
    );

    // The drive's own events: the script's state entry and nothing else, and it
    // ran. None of the nine bodies posts an event — `bot_update` is P5.47b's and
    // nothing fires it yet — so a timer, a dataserver or a state change here
    // would be this implementation's and not the pin's, and an empty trace would
    // mean the run never reached its handler at all. The flag is the second half
    // of that last claim: an event the drive queued and dropped arrives on the
    // same note carrying the dropped side (`thread.rs` 441-449 over 2435-2438),
    // so the name alone cannot tell a run that reached its handler from one that
    // never did. The lines above are the other witness — a dropped state entry
    // says nothing, and fails `wait_says` and the count under it — and this is
    // the one that names the cause.
    assert!(
        !run.ran.is_empty()
            && run
                .ran
                .iter()
                .all(|(event, completed)| *completed && event == "STATE_ENTRY"),
        "{name}: the drive reported {:?}, and only its own state entry ran to completion",
        run.ran
    );
}

/// The session's own state after the run, against the recording's out-of-band
/// lines: the count, the created record's three fields, the store's names and
/// the key the pin's `OutfitKey` folds the name to.
fn bot_cri_session(
    frame: &TerrainFrame,
    section: &BotCriSection,
    drawn: &[Uuid],
    created: Option<Uuid>,
) {
    let name = section.name.as_str();
    // The session's own count, read off the records: the pin's `session` line
    // counts `m_bots`, and a seed the section's script removed leaves no record
    // here either. The `seed-presence` lines read the seat instead, which no
    // frame door answers, and the file's header names why.
    let mut held = 0usize;
    for bot in drawn {
        let record = frame
            .bot_state(*bot)
            .expect("the frame is running")
            .blocking_wait()
            .expect("the frame answered the record");
        if record.is_some() {
            held += 1;
        }
    }
    if let Some(bot) = created {
        let record = frame
            .bot_state(bot)
            .expect("the frame is running")
            .blocking_wait()
            .expect("the frame answered the record");
        // `created` is `Some` exactly for the sections whose recording says
        // `created yes` — the caller derives it from that line — so this is the
        // created path and the record the create drew must be there.
        held += 1;
        let record = record.unwrap_or_else(|| panic!("{name}: the created bot holds no record"));
        assert_eq!(
            Some(record.owner),
            section.created_owner,
            "{name}: the record's owner is not the one the pin stored"
        );
        assert_eq!(
            Some(record.script_item),
            section.created_script_item,
            "{name}: the record's script item is not the item the drive carried"
        );
        assert_eq!(
            section.created_path_scripts,
            Some(record.path_scripts.len()),
            "{name}: the record registers {} path scripts, the pin's records {}",
            record.path_scripts.len(),
            section.created_path_scripts.expect("a count")
        );

        // The two reads the pin's module answers and the recording carries
        // out of band — `GetBotName` (`BotManager.cs` 582-588) and
        // `GetBotPosition` (1375-1382) — through the doors the calls bind.
        // The section's own `name=` and `pos=` lines already carry both
        // through the script; these read the same two facts straight off the
        // frame, so a handler that answered the script's lines from anywhere
        // but the session and the presence fails here too.
        let key = bot.to_string().into_bytes();
        let answer = bot_cri_scene_call(
            frame,
            ferroan_scripting::scene_ids::SCENE_BOT_GET_NAME,
            SceneOwner::Part(Uuid::from_u128(BOT_CRI_PART)),
            SceneArgs {
                texts: vec![key.clone()],
                ..SceneArgs::default()
            },
            section.item,
        );
        let SceneAnswer::Value(SceneValue::Text(got)) = &answer else {
            panic!("{name}: botGetName answered {answer:?} for the created bot");
        };
        assert_eq!(
            Some(&String::from_utf8_lossy(got).into_owned()),
            section.created_name.as_ref(),
            "{name}: the name read is not the one the pin's module holds"
        );

        let answer = bot_cri_scene_call(
            frame,
            ferroan_scripting::scene_ids::SCENE_BOT_GET_POS,
            SceneOwner::Part(Uuid::from_u128(BOT_CRI_PART)),
            SceneArgs {
                texts: vec![key],
                ..SceneArgs::default()
            },
            section.item,
        );
        let SceneAnswer::Value(SceneValue::Vector(got)) = &answer else {
            panic!("{name}: botGetPos answered {answer:?} for the created bot");
        };
        let recorded = section.created_pos.as_deref().unwrap_or_else(|| {
            panic!("{name}: the recording carries no position for a bot it created")
        });
        let mut parts = recorded.split(' ');
        for (index, component) in got.iter().enumerate() {
            let want: f32 = parts
                .next()
                .unwrap_or_else(|| {
                    panic!("{name}: the recorded position {recorded} is not three numbers")
                })
                .parse()
                .unwrap_or_else(|error| {
                    panic!("{name}: the recorded position {recorded} is not three numbers: {error}")
                });
            assert_eq!(
                *component, want,
                "{name}: the position's component {index} is {component}, the pin's module reads {want}"
            );
        }
        assert!(
            parts.next().is_none(),
            "{name}: the recorded position {recorded} carries more than three numbers"
        );
    }
    assert_eq!(
        held, section.session,
        "{name}: the session holds {held} records, the recording counts {}",
        section.session
    );
    if let Some((owner, names)) = &section.outfits {
        let got = frame
            .bot_outfit_names(*owner)
            .expect("the frame is running")
            .blocking_wait()
            .expect("the frame answered the store");
        assert_eq!(
            &got, names,
            "{name}: the store holds {got:?}, the recording carries {names:?}"
        );
        let key = crate::bot::outfit_key(*owner, &names[0]).to_string();
        assert_eq!(
            Some(uuid(&key)),
            section.outfit_key,
            "{name}: the pin's outfit key is not the key Ferroan folds the name to"
        );
    }
}

// ── The tests ────────────────────────────────────────────────────────────────

/// Every tie the recording holds to its own files and to the pin: the digest,
/// the section order, and each section's script hash against the file it names.
#[test]
fn the_recording_ties_to_its_files_and_to_the_pin() {
    let sections = bot_cri_recording();
    let mut assets = Vec::new();
    let mut items = Vec::new();
    for section in &sections {
        let source = section.source();
        assert_eq!(
            bot_cri_sha256(source.as_bytes()),
            section.script,
            "the {} section's script line does not cover its file",
            section.name
        );
        assets.push(section.asset);
        items.push(section.item);
        for seed in &section.seeds {
            assert!(
                BOT_CRI_SEED_KEYS.iter().any(|key| uuid(key) == *seed),
                "the {} section seeds a key this replay does not know: {seed}",
                section.name
            );
            // And the spec this replay seeds from that key is a real one: a name,
            // a seat off the origin and an owner. Only the first key's name, seat
            // and owner are pinned by the recording's own lines; `bot_cri_seed_spec`
            // carries what the other two keys are tied to, which is the `lists`
            // section's owner split and nothing of their name or seat.
            let (first, last, at, owner) = bot_cri_seed_spec(&seed.to_string());
            assert!(
                !first.is_empty() && !last.is_empty(),
                "the {} section's seed {seed} has no name",
                section.name
            );
            assert_ne!(
                at, [0.0; 3],
                "the {} section seeds {seed} at the origin",
                section.name
            );
            assert_ne!(
                owner,
                Uuid::nil(),
                "the {} section seeds {seed} with no owner",
                section.name
            );
        }
        // The seeds the recording names are the three it inserted in ascending
        // order, which is what makes the pin's insertion order and this side's
        // sorted order the same text.
        let mut sorted = section.seeds.clone();
        sorted.sort();
        assert_eq!(
            sorted, section.seeds,
            "the {} section's seeds are not in ascending order",
            section.name
        );
    }
    let mut unique_assets = assets.clone();
    unique_assets.sort();
    unique_assets.dedup();
    assert_eq!(
        unique_assets.len(),
        assets.len(),
        "two sections rezzed on one asset key, and the loader's bytecode cache \
         is keyed on it"
    );
    let mut unique_items = items.clone();
    unique_items.sort();
    unique_items.dedup();
    assert_eq!(
        unique_items.len(),
        items.len(),
        "two sections share one item key"
    );
}

/// All eleven sections, run and compared.
#[test]
fn every_section_matches_the_recording() {
    let sections = bot_cri_recording();
    for section in &sections {
        let name = section.name.clone();
        let frame = bot_cri_frame(section);
        for agent in &section.seated {
            bot_cri_seat(&frame, *agent);
        }
        let drawn: Vec<Uuid> = section
            .seeds
            .iter()
            .map(|seed| {
                let (first, last, at, owner) = bot_cri_seed_spec(&seed.to_string());
                bot_cri_seed(&frame, owner, first, last, at)
            })
            .collect();
        if let Some((owner, names)) = &section.outfits {
            let answer = bot_cri_scene_call(
                &frame,
                ferroan_scripting::scene_ids::SCENE_OWNER_SAVE_APPEARANCE,
                SceneOwner::Part(Uuid::from_u128(BOT_CRI_PART)),
                SceneArgs {
                    texts: vec![names[0].clone().into_bytes()],
                    ..SceneArgs::default()
                },
                section.item,
            );
            assert!(
                matches!(answer, SceneAnswer::Value(SceneValue::Key(_))),
                "{name}: the outfit save answered {answer:?}, not a key"
            );
            assert_eq!(
                frame
                    .bot_outfit_names(*owner)
                    .expect("the frame is running")
                    .blocking_wait()
                    .expect("the frame answered the store"),
                *names,
                "{name}: the save did not store the outfit"
            );
        }

        let source = bot_cri_substitute(section.source(), &drawn);
        let (outcome, mut run) = bot_cri_start(&frame, section, &source);
        // The ids the region's session holds after the run, read through the door
        // `botGetAllBotsInRegion` binds, for every section and not only the two
        // whose script created one.
        let region = bot_cri_list_ids(
            &bot_cri_scene_call(
                &frame,
                ferroan_scripting::scene_ids::SCENE_BOT_GET_ALL_BOTS_IN_REGION,
                SceneOwner::Part(Uuid::from_u128(BOT_CRI_PART)),
                SceneArgs::default(),
                section.item,
            ),
            &name,
        );
        // The created bot, for the sections whose script created one: the one id
        // the session holds that is not a seed.
        let created = if section.created {
            Some(
                region
                    .iter()
                    .find(|id| !drawn.contains(id))
                    .copied()
                    .expect("the section created a bot and the session holds none but the seeds"),
            )
        } else {
            None
        };
        // The region's list against the ids this section accounts for — the seeds
        // it drew, plus the one the create drew where the recording says
        // `created yes`. An id beyond those is a record the session holds that no
        // call in the section stored: a create the pin refused and the handler
        // stored anyway. Nothing else here sees it. The count `bot_cri_session`
        // compares reads only the section's own seeds, so the nine sections whose
        // recording says `created no` count the seed they hold or the seed their
        // script removed and a refused create that left a record behind moves
        // neither; and of those two, `module-off` and `create-refused`, the one
        // whose script reads the list itself would redden on its own `all=` or
        // `all-count=` line rather than on the record that caused it, which is
        // why this runs before the compare and not after it.
        let mut accounted: Vec<Uuid> = drawn.to_vec();
        accounted.extend(created);
        let leaked: Vec<Uuid> = region
            .iter()
            .copied()
            .filter(|id| !accounted.contains(id))
            .collect();
        assert!(
            leaked.is_empty(),
            "{name}: the refused create left a record behind: the region holds {leaked:?} \
             beyond the {} id(s) this section accounts for {accounted:?}",
            accounted.len()
        );
        bot_cri_compare(section, &drawn, &outcome, &mut run);
        bot_cri_session(&frame, section, &drawn, created);
    }
}

/// The list an answer carries, as ids.
fn bot_cri_list_ids(answer: &SceneAnswer, name: &str) -> Vec<Uuid> {
    match answer {
        SceneAnswer::Value(SceneValue::List(items)) => items
            .iter()
            .map(|item| match item {
                ferroan_scripting::ListValue::Text(bytes) => uuid(&String::from_utf8_lossy(bytes)),
                other => panic!("{name}: the list carries {other:?}, not a text id"),
            })
            .collect(),
        other => panic!("{name}: the list call answered {other:?}"),
    }
}

/// Three seeds whose insertion order is not their sorted order, and the only
/// three the frame holds.
///
/// [`TerrainFrame::create_bot`] draws the key — the door carries no agent id,
/// where the pin's `RespawnBot` takes one — so three draws come out ascending
/// one time in six, and a draw that does would leave the section below asserting
/// an inequality between two equal orders and proving nothing about the sort. An
/// ascending set is drawn again through the session's own remove door
/// ([`TerrainFrame::remove_bot`], the pin's `BotManager.RemoveBot` 558-574), so
/// the frame holds exactly the three the answer returns: the section asserts the
/// region list holds three bots and the owner's two, and a helper that left the
/// rejected draws behind would fail both for a reason this row's handler does not
/// own. Eight draws all ascending is one run in 6^8, and no draw nears the
/// shipped cap of 40 NPCs per scene (`crate::npc::DEFAULT_MAX_NPCS_PER_SCENE`).
fn bot_cri_three_out_of_order(frame: &TerrainFrame) -> (Uuid, Uuid, Uuid) {
    for _ in 0..8 {
        let third = bot_cri_seed(frame, uuid(BOT_CRI_OTHER), "Other", "Bot", BOT_CRI_AT_C);
        let first = bot_cri_seed(frame, uuid(BOT_CRI_OWNER), "Test", "Bot", BOT_CRI_AT);
        let second = bot_cri_seed(frame, uuid(BOT_CRI_OWNER), "Walk", "Bot", BOT_CRI_AT_B);
        let mut sorted = vec![third, first, second];
        sorted.sort();
        if sorted != vec![third, first, second] {
            return (third, first, second);
        }
        for (bot, owner) in [
            (third, uuid(BOT_CRI_OTHER)),
            (first, uuid(BOT_CRI_OWNER)),
            (second, uuid(BOT_CRI_OWNER)),
        ] {
            let removed = frame
                .remove_bot(bot, owner)
                .expect("the frame is running")
                .blocking_wait()
                .expect("the frame answered the remove");
            assert!(removed, "the session refused to remove the bot it holds");
        }
    }
    panic!(
        "eight draws of three drawn keys all came out ascending, which is one run in {}",
        6u64.pow(8)
    );
}

/// The divergence the recording cannot carry: the pin's two list bodies answer
/// the session's dictionary enumeration, insertion order while nothing is
/// removed, and Ferroan's session is a hash map whose handler answers the ids
/// sorted. This seeds three bots out of order and reads both lists back through
/// the bridge, which is the case a recording of ascending seeds cannot show.
#[test]
fn the_lists_answer_sorted_where_the_pin_answers_insertion_order() {
    let ini = ferroan_config::Config::parse(BOT_CRI_INI).expect("the ini parses");
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(BOT_CRI_PART);
    part.owner_id = uuid(BOT_CRI_OWNER);
    part.name = "BotCri".to_owned();
    part.group_position = BOT_CRI_AT;
    let mut row = crate::xml::blank_item(1);
    row.item_id = Uuid::from_u128(0x549_0011);
    row.inv_type = INV_TYPE_LSL;
    row.running = true;
    part.items.push(row);
    let frame = TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![part],
        }]),
        None,
        crate::PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        ini,
    )
    .expect("the frame opens");
    frame
        .set_npc_config(crate::npc::NpcModuleConfig::default())
        .expect("the frame is running")
        .blocking_wait()
        .expect("the config installed");

    // The third seed first and the first last, so the insertion order and the
    // sorted order differ: a session that answered its map's order would answer
    // these three in this order, and the sorted answer is the one this row's
    // handler gives.
    let (third, first, second) = bot_cri_three_out_of_order(&frame);
    let owner = SceneOwner::Part(Uuid::from_u128(BOT_CRI_PART));
    let item = Uuid::from_u128(0x549_0011);

    let all = bot_cri_scene_call(
        &frame,
        ferroan_scripting::scene_ids::SCENE_BOT_GET_ALL_BOTS_IN_REGION,
        owner,
        SceneArgs::default(),
        item,
    );
    let ids = bot_cri_list_ids(&all, "the region list");
    let mut want_all = vec![third, first, second];
    want_all.sort();
    assert_eq!(
        ids, want_all,
        "the region list is not the three seeds sorted, which is the order this row's handler answers and not the pin's dictionary's"
    );
    assert_ne!(
        ids,
        vec![third, first, second],
        "the region list answered the insertion order, which is the pin's and not this row's"
    );

    let mine = bot_cri_scene_call(
        &frame,
        ferroan_scripting::scene_ids::SCENE_BOT_GET_ALL_MY_BOTS_IN_REGION,
        owner,
        SceneArgs::default(),
        item,
    );
    // The answer as it comes, not sorted by the test: sorting it here would pass
    // a handler that answered the session's own order, which is the one thing
    // this test is here to refuse.
    let owned = bot_cri_list_ids(&mine, "the owner's list");
    let mut want_mine = vec![first, second];
    want_mine.sort();
    assert_eq!(
        owned, want_mine,
        "the owner's list is not the owner's two bots in the sorted order"
    );
    assert!(
        !owned.contains(&third),
        "the owner's list carries another owner's bot"
    );
}

/// The bound the pin reads no cap on: `BotManager.CreateBotIn` folds the outfit
/// name and hashes it (491-504 over `OutfitKey` 323-327) with no length test, and
/// Ferroan charges `region.bot-outfit-name-bytes` before it does, as Q515's
/// `save_outfit` does under the same route (`docs/LIMITS.md`,
/// `docs/found/Q515.md`). That order is read off the code and not asserted here,
/// because the fold is a side-effect-free read: the charge sits above the lookup
/// (`frame.rs` 13282 over 13292) and swapping the two changes no observable
/// answer, so no test can tell them apart. Both sides of the bound are driven
/// here, because a bound that refused everything would pass the recording's
/// sections.
#[test]
fn an_outfit_name_past_its_bound_is_refused_before_the_create() {
    let sections = bot_cri_recording();
    let plain = sections
        .iter()
        .find(|section| section.name == "create-plain")
        .expect("the recording holds the plain create");
    let frame = bot_cri_frame(plain);
    let owner = SceneOwner::Part(Uuid::from_u128(BOT_CRI_PART));

    // The bound, as the row documents it: 255 bytes, and the name is charged in
    // bytes and not in characters.
    let bound = crate::bot::OUTFIT_NAME_BYTES;
    assert_eq!(
        bound, 255,
        "the bound is not the number the LIMITS row documents"
    );
    let at_bound = "a".repeat(bound);
    // Two-byte characters, so the name is over the bound in bytes and well under
    // it in characters: a bound charged in characters would admit this one.
    let over_bound = "é".repeat(bound / 2 + 1);
    assert_eq!(
        over_bound.len(),
        bound + 1,
        "the over-bound name is not one byte over"
    );
    assert!(
        over_bound.chars().count() < bound,
        "the test's own name is not under the bound in characters"
    );

    let args = |outfit: &str| SceneArgs {
        texts: vec![
            b"Test".to_vec(),
            b"Bot".to_vec(),
            outfit.as_bytes().to_vec(),
        ],
        vectors: vec![BOT_CRI_AT],
        ints: vec![0],
        ..SceneArgs::default()
    };
    let at = bot_cri_scene_call(
        &frame,
        ferroan_scripting::scene_ids::SCENE_BOT_CREATE_BOT,
        owner,
        args(&at_bound),
        plain.item,
    );
    match at {
        SceneAnswer::ValueDelayed {
            value, sleep_ms, ..
        } => {
            assert!(
                matches!(&value, SceneValue::Key(key)
                    if !key.is_empty() && key.as_slice() != BOT_CRI_NULL_KEY.as_bytes()),
                "the bound-length name answered {value:?}, not a key of its own"
            );
            assert_eq!(sleep_ms, 2000, "the create did not leave the body's 2000");
        }
        other => panic!("the bound-length name answered {other:?}"),
    }

    let over = bot_cri_scene_call(
        &frame,
        ferroan_scripting::scene_ids::SCENE_BOT_CREATE_BOT,
        owner,
        args(&over_bound),
        plain.item,
    );
    match over {
        SceneAnswer::ValueDelayed {
            value,
            sleep_ms,
            shout,
        } => {
            assert!(
                matches!(&value, SceneValue::Key(key) if key == BOT_CRI_NULL_KEY.as_bytes()),
                "the over-bound name answered {value:?}, not the all-zeros key text"
            );
            assert_eq!(sleep_ms, 2000, "the refusal did not leave the body's 2000");
            // The bound is Ferroan's own, so its refusal wears the pin's one
            // create-failure reason (`BotManager.cs` 535-539, which the body
            // shouts for every `null`-free reason). What this test asserts of the
            // refusal is that shout and the two fields around it, and no more: the
            // report beside it is asserted one door up, at `frame.rs`'s
            // `an_outfit_name_past_the_bound_is_refused_at_the_create_door`, which
            // reads the `region.bot-outfit-name-bytes` counter across the refusal
            // and across a name at the bound (44178-44189). The module doc of
            // `frame/scene_bot_identity.rs` records the mapping.
            assert_eq!(
                shout.as_deref(),
                Some(BOT_CRI_CAP_REFUSAL),
                "the over-bound refusal is not the create's one failure reason"
            );
        }
        other => panic!("the over-bound name answered {other:?}"),
    }

    // The refusal stored nothing the session can show: it holds the one bot the
    // bound-length name created and no second. The outfit store is not read here,
    // and reading it could not falsify a reordering of this door either: a create
    // never writes the store — the only production `store_outfit` is
    // `save_outfit`'s, at `frame.rs` 27353 under its own `SAVE_ROUTE` bound at
    // 27331 — so `create_bot` reads it through `bot_appearance` (13292) and writes
    // nothing, and an empty listing here would hold under every ordering of a path
    // that has no write to reorder.
    let all = bot_cri_scene_call(
        &frame,
        ferroan_scripting::scene_ids::SCENE_BOT_GET_ALL_BOTS_IN_REGION,
        owner,
        SceneArgs::default(),
        plain.item,
    );
    assert_eq!(
        bot_cri_list_ids(&all, "the region list").len(),
        1,
        "the over-bound create left a bot behind"
    );
}

/// The gone host: the pin's bodies read `m_host.OwnerID` with no null test, so a
/// script whose part the store no longer holds dies with a
/// `NullReferenceException`, and Ferroan answers the zero caller as every scene
/// read and write has since Q432c. No recording can carry it — every section's
/// script lives on a part the harness holds for the whole run — so four calls are
/// driven through the request channel here against a part the store does not
/// hold: the three that read the owner (the my-bots list, the create and the
/// remove, the last two of which the pin's `finally` still posts on the
/// exception's way out) and the region list, which reads no owner and answers the
/// region's bots either way. `botGetPos` is the fourth that reads the owner and is
/// not driven: a nil caller is the one caller `crate::bot::permits` admits for
/// every record, so a gone host changes nothing its answer can show, and the
/// gate's refusal is what the recording's `not-owner-identity` section carries.
#[test]
fn a_gone_host_answers_the_zero_caller() {
    let sections = bot_cri_recording();
    let plain = sections
        .iter()
        .find(|section| section.name == "create-plain")
        .expect("the recording holds the plain create");
    let frame = bot_cri_frame(plain);
    let gone = SceneOwner::Part(Uuid::from_u128(0x549_0099));

    // A bot the real owner holds, so the my-bots read has something to filter.
    let seed = bot_cri_seed(&frame, uuid(BOT_CRI_OWNER), "Test", "Bot", BOT_CRI_AT);
    let mine = bot_cri_scene_call(
        &frame,
        ferroan_scripting::scene_ids::SCENE_BOT_GET_ALL_MY_BOTS_IN_REGION,
        gone,
        SceneArgs::default(),
        plain.item,
    );
    assert!(
        bot_cri_list_ids(&mine, "the gone host's my-bots list").is_empty(),
        "the zero caller owns the real owner's bot"
    );
    let held = bot_cri_scene_call(
        &frame,
        ferroan_scripting::scene_ids::SCENE_BOT_GET_ALL_BOTS_IN_REGION,
        gone,
        SceneArgs::default(),
        plain.item,
    );
    assert_eq!(
        bot_cri_list_ids(&held, "the gone host's region list"),
        vec![seed],
        "the region list is not the session's, whatever the caller"
    );

    // The create from a gone host: the pin's body reads `m_host.OwnerID` with no
    // null test (18569) and dies with a `NullReferenceException` inside the
    // `try`, whose `finally` still posts the all-zeros key (18561, 18580) — so
    // the script sees the refusal's key with no shout, and the region keeps
    // running. Ferroan answers the zero caller, which the create door admits as
    // an unowned NPC, and the record holds the zero id.
    let created = bot_cri_scene_call(
        &frame,
        ferroan_scripting::scene_ids::SCENE_BOT_CREATE_BOT,
        gone,
        SceneArgs {
            texts: vec![b"Test".to_vec(), b"Bot".to_vec(), Vec::new()],
            vectors: vec![BOT_CRI_AT],
            ints: vec![0],
            ..SceneArgs::default()
        },
        plain.item,
    );
    let SceneAnswer::ValueDelayed {
        value,
        sleep_ms,
        shout,
    } = &created
    else {
        panic!("the gone host's create answered {created:?}");
    };
    assert_eq!(*sleep_ms, 2000, "the gone host's create left no 2000");
    assert_eq!(shout.as_deref(), None, "the gone host's create shouted");
    let SceneValue::Key(key) = value else {
        panic!("the gone host's create answered {value:?}");
    };
    assert_ne!(
        key,
        BOT_CRI_NULL_KEY.as_bytes(),
        "the gone host's create was refused"
    );
    let drawn = uuid(&String::from_utf8_lossy(key));
    assert_eq!(
        frame
            .bot_state(drawn)
            .expect("the frame is running")
            .blocking_wait()
            .expect("the frame answered the record")
            .map(|record| record.owner),
        Some(Uuid::nil()),
        "the gone host's create stored an owner the zero caller is not"
    );

    // The remove from a gone host, through the door the call binds: the zero
    // caller is the one caller `crate::bot::permits` admits for every record
    // (`BotManager.cs` 482-486's `callerID.IsZero()`), so the remove runs where
    // the pin's body would have died reading the owner. The record goes and the
    // seat goes with it, which is the divergence `docs/found/Q549.md` records.
    let removed = bot_cri_scene_call(
        &frame,
        ferroan_scripting::scene_ids::SCENE_BOT_REMOVE_BOT,
        gone,
        SceneArgs {
            texts: vec![seed.to_string().into_bytes()],
            ..SceneArgs::default()
        },
        plain.item,
    );
    assert!(
        matches!(removed, SceneAnswer::ValueDelayed { sleep_ms: 1000, .. }),
        "the gone host's remove answered {removed:?}"
    );
    assert!(
        frame
            .bot_state(seed)
            .expect("the frame is running")
            .blocking_wait()
            .expect("the frame answered the record")
            .is_none(),
        "the removed bot still holds a record"
    );
}

/// One frame over `[InWorldz.Phlox]`'s `ChatThrottle` at the given state, the
/// three readings Q558's pause test takes
/// (`frame/tests/iw_search_replay.rs`'s `iws_chat_frame`): no `[InWorldz.Phlox]`
/// section at all and the key at `true` are two readings of one default and must
/// agree (`crates/ferroan-scripting/src/throttles.rs` 73-76, 89-98), and only
/// `false` drops the pause. The base ini below therefore carries no
/// `[InWorldz.Phlox]` section: writing one unconditionally would make `None` a
/// fourth reading — the shared test set-up's `ChatThrottle = false` — instead of
/// the pin's default, and the two readings must agree is the claim this helper
/// exists to witness.
fn bot_cri_chat_frame(chat_throttle: Option<bool>) -> TerrainFrame {
    let mut text = String::from("[Startup]\nphysics = Jolt\n");
    if let Some(on) = chat_throttle {
        text.push_str("\n[InWorldz.Phlox]\nChatThrottle = ");
        text.push_str(if on { "true" } else { "false" });
        text.push('\n');
    }
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(BOT_CRI_PART);
    part.owner_id = uuid(BOT_CRI_OWNER);
    part.name = "BotCri".to_owned();
    part.group_position = BOT_CRI_AT;
    let mut row = crate::xml::blank_item(1);
    row.item_id = Uuid::from_u128(0x549_0012);
    row.inv_type = INV_TYPE_LSL;
    row.running = true;
    part.items.push(row);
    let frame = TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![part],
        }]),
        None,
        crate::PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        ferroan_config::Config::parse(&text).expect("the region ini parses"),
    )
    .expect("the frame opens");
    frame
        .set_npc_config(crate::npc::NpcModuleConfig::default())
        .expect("the frame is running")
        .blocking_wait()
        .expect("the config installed");
    frame
}

/// The one refusal among the nine whose pause the pin's wrapper decides, and the
/// one the recording carries in a single stance: `NotImplemented("botChangeOwner")`
/// (18637) is a `ScriptShoutError` (278 over 269-273), and its `ChatSleep`
/// (258-261) leaves the engine's 15 ms under `ChatThrottle` and nothing without
/// it. The recording's own config turns the throttle off, so its `change-owner`
/// section carries no wake and the replay above runs that stance; this drives the
/// same call through the bridge over all three switch states and holds Ferroan's
/// side against the pin's pair — `AnErrorHalcyonPausedOnPauses15Ms`
/// (`ErrorPauseTests.cs` 245-251) with it on and
/// `WithChatThrottleOffAnErrorDoesNotPause` (255-261) with it off — which is the
/// witness Q558's pause test is for the inventory refusals. The create's own
/// pause is the body's `SysReturn` delay (18560, 2000 ms) and its refusal runs
/// through the plain `ShoutError` (18575), so neither reads this switch.
///
/// The shout text is written out rather than built with the frame's own
/// `script_error_shout`, so `ShoutError`'s `Script error: ` prefix (658-663) is
/// pinned here and not copied into the test from the code under test.
#[test]
fn the_change_owner_refusal_pauses_with_the_chat_throttle() {
    const REFUSAL: &str = "Script error: Command not implemented: botChangeOwner";
    for (chat_throttle, want_sleep) in [
        (Option::<bool>::None, 15u32),
        (Some(true), 15),
        (Some(false), 0),
    ] {
        let frame = bot_cri_chat_frame(chat_throttle);
        let answer = bot_cri_scene_call(
            &frame,
            ferroan_scripting::scene_ids::SCENE_BOT_CHANGE_OWNER,
            SceneOwner::Part(Uuid::from_u128(BOT_CRI_PART)),
            SceneArgs {
                texts: vec![
                    BOT_CRI_NULL_KEY.as_bytes().to_vec(),
                    uuid(BOT_CRI_OTHER).to_string().into_bytes(),
                ],
                ..SceneArgs::default()
            },
            Uuid::from_u128(0x549_0012),
        );
        match answer {
            SceneAnswer::ValueDelayed {
                value,
                sleep_ms,
                shout,
            } => {
                assert!(
                    matches!(value, SceneValue::Void),
                    "with ChatThrottle at {chat_throttle:?} the refusal answered {value:?}, not nothing"
                );
                assert_eq!(
                    sleep_ms, want_sleep,
                    "with ChatThrottle at {chat_throttle:?} the refusal left {sleep_ms} ms, and the pin's ChatSleep (258-261) leaves {want_sleep}"
                );
                assert_eq!(
                    shout.as_deref(),
                    Some(REFUSAL),
                    "with ChatThrottle at {chat_throttle:?} the refusal is not the pin's `NotImplemented` text"
                );
            }
            other => {
                panic!("with ChatThrottle at {chat_throttle:?} the refusal answered {other:?}")
            }
        }
    }
}
