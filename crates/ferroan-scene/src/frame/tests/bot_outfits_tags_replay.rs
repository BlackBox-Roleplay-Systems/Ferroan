// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q638's (P5.47c) bot outfits and tags against the pin:
//! `fixtures/npc/bot-outfits-tags.txt`, written by `tools/npc-oracle` from the
//! pinned `BotManager.cs`, `IBotManager.cs`, `NPCModule.cs` and `INPCModule.cs`
//! compiled as single files over the doubled `Scene`, `ScenePresence`,
//! `NPCAvatar` and `AvatarAppearance` the fixture's own `doubles` row names, at
//! Pin10 `7dbaf74dd6`.
//!
//! Fifty scenarios in five families: the save (twelve), the remove (five), the
//! change (ten), the listing (four), the six tagging doors over one record's
//! set, the three `RemoveBotsWithTag` passes, and one that runs every door
//! over one bot. The oracle compiles `BotManager.cs` and `NPCModule.cs` from
//! the pin and not `NPCAvatar.cs`, `ScenePresence.cs` or `Scene.cs`, so a
//! block records what the **doors** decided and what they handed the doubles:
//! the gate (`GetBotWithPermission` 276–282, and its absence on the four read
//! doors), the caller's owner argument keying both maps (1636–1637,
//! 1672–1673), the copy's tag against the seat the door read, the reason
//! vocabulary verbatim, and the tag set under the six doors. What those three
//! uncompiled files do next is cited in `frame/scene_bot_outfits_tags.rs`,
//! `bot.rs` and `npc.rs`, and pinned by the dedicated tests below.
//!
//! Four things the fixture records and Ferroan cannot measure the same way,
//! each named where it sits. `stored_copied_with_true` is the pin's
//! copy-constructor flag over the doubled `AvatarAppearance` (`Stubs.cs`
//! 242–252), which Ferroan's owned copy has no counterpart for;
//! `stored_look_tag`, `stored_look_is_the_seat` and the whole change family
//! witness the same copy instead. The three `persistence_*` rows and
//! `persistence_before_remove` count the pin's persistence notice (573), which
//! reaches a manager Ferroan's frame holds none of — Q631's precedent, so the
//! rows skip with that reason. `send_appearance_calls` counts the doubled
//! scene's send (`NPCModule.cs` 145–146): the pin counts the avatar factory
//! once per NPC, while Ferroan sends one appearance packet per other open
//! viewer and the rig holds exactly one, so the count is compared against the
//! `'A'` packets the owner's feed carries. And the LSL doors are not recorded
//! at all: `LSLSystemAPI.cs`'s `NpcSaveOutfit` and the two `osNpc*Appearance`
//! forms (14347–14353, 14390–14411), the five `bot*Outfit` functions
//! (18747–18860) and the six `bot*Tag` functions (19416–19485) are
//! script-engine code the oracle does not compile, and `docs/found/Q638.md`
//! names which is which.

use super::*;

/// The ids this module's scenarios use, distinct from every other test's. The
/// fixture records no raw id — every drawn value is a relation — so these are
/// the test's own and not the oracle's, which draws `UUID.Random()` per
/// scenario. `Q638_FIXED_OWNER` is the one id the oracle fixes:
/// `save-outfit-fixed-owner-key` parses `11111111-2222-3333-4444-555555555555`
/// and records the literal key the door returns for it.
const Q638_OWNER: u128 = 0x638_0001;
const Q638_STRANGER: u128 = 0x638_0002;
const Q638_GHOST: u128 = 0x638_0003;
const Q638_SECOND_OWNER: u128 = 0x638_0004;
const Q638_FIXED_OWNER: u128 = 0x11111111222233334444555555555555;

// ── the nine doors, over `answer`, as [`give_door`] and [`sit_bot_door`] read theirs ──

/// `BotManager.SaveBotOutfit` (`BotManager.cs` 1628–1650) through the frame's
/// own dispatch arm — the arm, and not the thin door, because the fixture's
/// verdicts are the body's: the name bound runs at the thin door and the bound
/// tests below drive it there over a `TerrainFrame`.
fn save_door(
    scene: &mut Scene,
    bot: Uuid,
    outfit_name: &str,
    owner: Uuid,
) -> crate::npc::BotSaveOutfitVerdict {
    let (reply, done) = pending();
    assert!(answer(
        Request::SaveBotOutfit {
            bot,
            outfit_name: outfit_name.to_owned(),
            owner,
            reply,
        },
        scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    done.blocking_wait().unwrap()
}

/// `BotManager.RemoveOutfitFromDatabase` (`BotManager.cs` 1652–1664) through
/// the dispatch arm. The pin's method answers void, so this does too.
fn remove_outfit_door(scene: &mut Scene, owner: Uuid, outfit_name: &str) {
    let (reply, done) = pending();
    assert!(answer(
        Request::RemoveBotOutfit {
            owner,
            outfit_name: outfit_name.to_owned(),
            reply,
        },
        scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    done.blocking_wait().unwrap();
}

/// `BotManager.ChangeBotOutfit` (`BotManager.cs` 1666–1691) through the
/// dispatch arm, with the module's dropped bool (1690) and all.
fn change_door(
    scene: &mut Scene,
    bot: Uuid,
    outfit_name: &str,
    owner: Uuid,
) -> crate::npc::BotChangeOutfitVerdict {
    let (reply, done) = pending();
    assert!(answer(
        Request::ChangeBotOutfit {
            bot,
            outfit_name: outfit_name.to_owned(),
            owner,
            reply,
        },
        scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    done.blocking_wait().unwrap()
}

/// `BotManager.AddTagToBot` (`BotManager.cs` 1708–1713) through the dispatch
/// arm. The answer is whether the door ran, the pin's method answering void.
fn add_tag_door(scene: &mut Scene, bot: Uuid, tag: &str, owner: Uuid) -> bool {
    let (reply, done) = pending();
    assert!(answer(
        Request::AddBotTag {
            bot,
            tag: tag.to_owned(),
            owner,
            reply,
        },
        scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    done.blocking_wait().unwrap()
}

/// `BotManager.RemoveTagFromBot` (`BotManager.cs` 1715–1720) through the
/// dispatch arm.
fn remove_tag_door(scene: &mut Scene, bot: Uuid, tag: &str, owner: Uuid) -> bool {
    let (reply, done) = pending();
    assert!(answer(
        Request::RemoveBotTag {
            bot,
            tag: tag.to_owned(),
            owner,
            reply,
        },
        scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    done.blocking_wait().unwrap()
}

/// `BotManager.BotHasTag` (`BotManager.cs` 1722–1727) through the dispatch
/// arm. The door takes no caller, as the pin's does.
fn has_tag_door(scene: &mut Scene, bot: Uuid, tag: &str) -> bool {
    let (reply, done) = pending();
    assert!(answer(
        Request::BotHasTag {
            bot,
            tag: tag.to_owned(),
            reply,
        },
        scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    done.blocking_wait().unwrap()
}

/// `BotManager.GetBotTags` (`BotManager.cs` 1729–1734) through the dispatch
/// arm, in the slot order the pin's `HashSet<string>` enumerates in.
fn tags_door(scene: &mut Scene, bot: Uuid) -> Vec<String> {
    let (reply, done) = pending();
    assert!(answer(
        Request::BotTags { bot, reply },
        scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    done.blocking_wait().unwrap()
}

/// `BotManager.GetBotsWithTag` (`BotManager.cs` 1736–1754) through the
/// dispatch arm. The door takes no caller at all, as the pin's does.
fn bots_with_tag_door(scene: &mut Scene, tag: &str) -> Vec<Uuid> {
    let (reply, done) = pending();
    assert!(answer(
        Request::BotsWithTag {
            tag: tag.to_owned(),
            reply,
        },
        scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    done.blocking_wait().unwrap()
}

/// `BotManager.RemoveBotsWithTag` (`BotManager.cs` 1756–1776) through the
/// dispatch arm. The pin's method answers void; the answer here is the ids the
/// pass removed, which Ferroan's side of the fixture asserts beside the gone
/// lines and not against a recorded row.
fn remove_bots_with_tag_door(scene: &mut Scene, tag: &str, owner: Uuid) -> Vec<Uuid> {
    let (reply, done) = pending();
    assert!(answer(
        Request::RemoveBotsWithTag {
            tag: tag.to_owned(),
            owner,
            reply,
        },
        scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    done.blocking_wait().unwrap()
}
// ── the rigs ───────────────────────────────────────────────────────────────────

/// A bare scene with an owner seated and one bot created for it, the shape
/// `BotActionsScene` (`Program.cs`) builds and the save, remove, listing and
/// tagging families run over: the same seat, the position [`bot_input`]
/// carries, and the record `create_bot` stores with the module's NPC entry
/// beside it. The attachments recorder is not installed here — the families
/// that read none of its calls run faster without it — and the witness rig
/// below installs it for the change family, which reads them.
fn outfit_scene() -> (Scene, Uuid, Uuid) {
    let mut scene = bare_scene();
    let owner = Uuid::from_u128(Q638_OWNER);
    seat_owner(&mut scene, owner, 1);
    let bot = create_bot(&mut scene, bot_input(owner, Uuid::nil(), "", true)).expect("the bot");
    (scene, owner, bot)
}

/// [`outfit_scene`] plus the attachments recorder and a handle on the owner's
/// viewer feed, the shape the change family and the all-doors scenario run
/// over: [`RecordingAttachments`] carries the pin's doubled-scene log's
/// attachments half (the delete, the rez and their silent flags), the feed
/// carries the send half as the `'A'` and `'M'` packets, and [`seat_owner`]
/// discards its own feed handle, so the witness clones the one the scene
/// holds after seating.
fn witness_scene() -> (
    Scene,
    Uuid,
    Arc<ViewerFeed>,
    Arc<RecordingAttachments>,
    Uuid,
) {
    let mut scene = bare_scene();
    let owner = Uuid::from_u128(Q638_OWNER);
    let recorder = Arc::new(RecordingAttachments::default());
    install_attachments(&mut scene, &recorder);
    seat_owner(&mut scene, owner, 1);
    let feed = Arc::clone(&scene.viewers.get(&owner).unwrap().link.feed);
    let bot = create_bot(&mut scene, bot_input(owner, Uuid::nil(), "", true)).expect("the bot");
    (scene, owner, feed, recorder, bot)
}

/// The two-owner rig `remove-outfit-other-owner` and `outfits-list-other-owner`
/// stage: the pin's `NewBotWorld()` with two owners seated under their own
/// looks and one bot created for each.
fn two_owner_scene() -> (Scene, Uuid, Uuid, Uuid, Uuid) {
    let mut scene = bare_scene();
    let first = Uuid::from_u128(Q638_OWNER);
    let second = Uuid::from_u128(Q638_SECOND_OWNER);
    seat_owner(&mut scene, first, 4);
    seat_owner(&mut scene, second, 5);
    let bot1 =
        create_bot(&mut scene, bot_input(first, Uuid::nil(), "", true)).expect("the first bot");
    let bot2 =
        create_bot(&mut scene, bot_input(second, Uuid::nil(), "", true)).expect("the second bot");
    (scene, first, second, bot1, bot2)
}

// ── the staging helpers ────────────────────────────────────────────────────────

/// `RetagBot` (`Program.cs`): the bot's seat wears a look distinguishable from
/// the owner's, the way `ChangeBotOutfit`'s module call
/// (`NPCModule.cs` 137–139) does. The marker is the fixture's tag as bytes, so
/// [`seat_tag`] and [`look_tag`] read the two sides of one comparison as the
/// same word.
fn retag(scene: &mut Scene, bot: Uuid, marker: u8) {
    assert!(
        set_npc_appearance(scene, bot, &marked(marker)),
        "the retag to marker {marker} was refused"
    );
}

/// `sp.IsChildAgent = true`, the flag the owner's save refuses on
/// (`BotManager.cs` 1601–1606) and the bot's save does not test (1634–1635),
/// and the module's appearance call does (`NPCModule.cs` 123–125).
fn make_child(scene: &mut Scene, agent: Uuid) {
    let Some(avatar) = scene.presences.get_mut(&agent) else {
        panic!("the scenario has no presence to make a child");
    };
    avatar.body.set_child(true);
}

/// The scene's own removal of the presence, which stands in for the oracle's
/// `Scene.RemoveClient(bot, false)`: the session still holds the record and the
/// gate still admits, and `GetBotSP` (317–321) answers null so the save refuses
/// and the module's call drops.
fn drop_presence(scene: &mut Scene, bot: Uuid) {
    scene.presences.remove(&bot);
}

/// The stranger and the ghost, as functions and not as constants read inline, so
/// the comparison and the bound tests below agree on which is which. The oracle
/// draws `UUID.Random()` for both; these are the test's own.
fn stranger_id() -> Uuid {
    Uuid::from_u128(Q638_STRANGER)
}

/// An id the session never held: `GetBot` (267–274) answers null for it.
fn ghost_id() -> Uuid {
    Uuid::from_u128(Q638_GHOST)
}

/// The marker of a look's bytes read back as the fixture's tag, over the full
/// table [`seat_tag`] carries plus the stranger's `[8]`, which no bot seat in
/// this module wears but the two-owner rig's stranger does.
fn look_tag(look: &[u8]) -> &'static str {
    match look {
        [1] => "owner-look",
        [2] => "winter-look",
        [3] => "spring-look",
        [4] => "first-look",
        [5] => "second-look",
        [6] => "bot-look",
        [7] => "other-look",
        [8] => "stranger-look",
        [] => "<untagged>",
        other => panic!("the look carries the untagged marker {other:?}"),
    }
}

/// The tag the owner's own seat wears, read off the viewer the seating left —
/// `save-outfit-owner`'s `owner_seat_tag`, which says the owner's look never
/// moved while the bot's did.
fn owner_seat_tag(scene: &Scene, owner: Uuid) -> &'static str {
    look_tag(&scene.viewers.get(&owner).unwrap().link.look.visual_params)
}

/// The pin's `world.Log.Reset()`, whose packet half is the owner's feed: the
/// staging's `'A'` and `'M'` packets drop, so the counts the change family
/// records read only what the door under comparison sent.
fn witness_reset(feed: &ViewerFeed) {
    let _ = feed.take_avatar_packets(usize::MAX);
}

/// The pin's `world.Log.Reset()` snapshot, whose attachments half is the
/// recorder's call count: the scenarios that record `call_count` read the
/// calls past it, as `world.Log.Calls.Count` reads the calls after the reset.
fn witness_snapshot(recorder: &RecordingAttachments) -> usize {
    recorded_calls(recorder).len()
}

/// The pin's `world.Log.Order` over the calls past the snapshot, in the log's
/// own words: the delete carries its silent flag, the rez stands, and the two
/// sends the module's chain runs after them (`NPCModule.cs` 145–146) close the
/// order, because the feed counts them as packets and not as recorder calls.
fn witness_order(recorder: &RecordingAttachments, since: usize) -> String {
    let mut order: Vec<String> = recorded_calls(recorder)[since..]
        .iter()
        .map(|(kind, _agent, silent)| match *kind {
            "delete" => format!("delete-silent-{}", silent),
            other => other.to_string(),
        })
        .collect();
    order.push("send-appearance".to_owned());
    order.push("send-anim-pack".to_owned());
    order.join(",")
}

/// The count of `'A'` packets in a drained feed, the pin's
/// `world.Log.CountOf("send-appearance")` read the way Ferroan's wire carries
/// it: one appearance packet per other open viewer, and the rig holds one.
fn send_appearance_count(feed: &ViewerFeed) -> i64 {
    packet_kinds(feed)
        .iter()
        .filter(|(kind, _agent)| *kind == 'A')
        .count() as i64
}

// ── the fixture ───────────────────────────────────────────────────────────────

/// The bot-outfits-tags fixture, parsed into one row map per scenario, as
/// [`bot_anim_profile_fixture`] reads the bot-anim-profile one's.
fn bot_outfits_tags_fixture() -> HashMap<String, HashMap<String, String>> {
    let table = include_str!("../../../../../fixtures/npc/bot-outfits-tags.txt");
    let mut rows: HashMap<String, HashMap<String, String>> = HashMap::new();
    let mut block: Option<String> = None;
    for line in table.lines() {
        if let Some(name) = line.strip_prefix("scenario ") {
            block = Some(name.to_owned());
            rows.entry(name.to_owned()).or_default();
            continue;
        }
        let Some(name) = block.as_deref() else {
            continue;
        };
        let Some((key, value)) = line.split_once(' ') else {
            continue;
        };
        rows.get_mut(name)
            .unwrap()
            .insert(key.to_owned(), value.to_owned());
    }
    for required in [
        "save-outfit-owner",
        "save-outfit-fixed-owner-key",
        "save-outfit-case-fold",
        "save-outfit-two-names",
        "save-outfit-empty-name",
        "save-outfit-whitespace-name",
        "save-outfit-stranger",
        "save-outfit-nil-caller",
        "save-outfit-unknown-bot",
        "save-outfit-after-remove",
        "save-outfit-without-presence",
        "save-outfit-child-presence",
        "remove-outfit-both-maps",
        "remove-outfit-unknown-name",
        "remove-outfit-case-fold",
        "remove-outfit-twice",
        "remove-outfit-other-owner",
        "change-outfit-owner",
        "change-outfit-not-found",
        "change-outfit-stranger",
        "change-outfit-nil-caller",
        "change-outfit-unknown-bot",
        "change-outfit-after-remove",
        "change-outfit-without-presence",
        "change-outfit-case-fold",
        "change-outfit-two-looks",
        "change-outfit-child-presence",
        "outfits-list-empty",
        "outfits-list-two-raw",
        "outfits-list-remove-then-add",
        "outfits-list-fold-replace",
        "outfits-list-other-owner",
        "tag-add-owner",
        "tag-add-duplicate",
        "tag-add-stranger",
        "tag-add-nil-caller",
        "tag-add-unknown-bot",
        "tag-add-after-remove",
        "tag-remove-owner",
        "tag-remove-missing",
        "tag-read-takes-no-caller",
        "tag-remove-nil-caller",
        "tag-read-after-remove",
        "tag-get-raw",
        "tag-remove-then-add",
        "tag-bots-with-two-of-three",
        "tag-bots-with-empty-tag",
        "tag-bots-with-unknown-tag",
        "bots-list-position-after-removal",
        "tag-remove-bots-with-owner",
        "tag-remove-bots-with-empty-tag",
        "tag-remove-bots-with-none",
        "all-outfits-tags-over-one-bot",
    ] {
        assert!(rows.contains_key(required), "the fixture lost {required}");
    }
    rows
}
// ── what the doors decided, read off the fixture ──────────────────────────────

/// The four state lines every scenario in the write families records, read off
/// the scene the doors were driven over. `asked` is the id the scenario named,
/// which is not the bot's in the two unknown-id scenarios.
///
/// As Q636's and Q637's do, `record_present` and `is_bot` are the pin's two
/// reads of one dictionary (`GetBot` 267–274 and `IsBot` 576–580) and Ferroan
/// has one answer for both; saying so is the point, since a gate keyed on the
/// NPC record alone would pass a stranger scenario and fail these.
fn check_gate_flags(
    rows: &HashMap<String, HashMap<String, String>>,
    scenario: &str,
    scene: &mut Scene,
    asked: Uuid,
) {
    let flag = |key: &str| fixture_flag(rows, scenario, key);
    let record = bot_state(scene, asked).is_some();
    assert_eq!(flag("record_present"), record, "{scenario}: record_present");
    assert_eq!(flag("is_bot"), record, "{scenario}: is_bot");
    assert_eq!(
        flag("module_record_present"),
        scene.npcs.contains_key(&asked),
        "{scenario}: module_record_present"
    );
    assert_eq!(
        flag("presence_present"),
        scene.presences.contains_key(&asked),
        "{scenario}: presence_present"
    );
}

/// The three state lines one id of a `RemoveBotsWithTag` (1756–1776) answer
/// carries, following `AppendIdGoneVerdicts` (`Program.cs`): the session's
/// record, the module's dictionary and the presence, each read after the pass.
fn check_id_gone(
    rows: &HashMap<String, HashMap<String, String>>,
    scenario: &str,
    scene: &mut Scene,
    index: usize,
    bot: Uuid,
) {
    let record_gone = bot_state(scene, bot).is_none();
    assert_eq!(
        record_gone,
        fixture_flag(rows, scenario, &format!("id{index}_record_gone")),
        "{scenario}: id{index}_record_gone"
    );
    let npc_gone = !scene.npcs.contains_key(&bot);
    assert_eq!(
        npc_gone,
        fixture_flag(rows, scenario, &format!("id{index}_npc_gone")),
        "{scenario}: id{index}_npc_gone"
    );
    let presence_gone = !scene.presences.contains_key(&bot);
    assert_eq!(
        presence_gone,
        fixture_flag(rows, scenario, &format!("id{index}_presence_gone")),
        "{scenario}: id{index}_presence_gone"
    );
}

/// What `GetBotOutfitsByOwner` (1693–1702) answered, following
/// `AppendOutfitListVerdicts`: the count and the names, each row read **in
/// position**. The pin answers `names.Values.ToList()` (1699) over a
/// `Dictionary<UUID, string>` (150–151) and Ferroan's [`crate::bot::SlotMap`]
/// keeps that collection's slot order, so the two answer the same words in the
/// same order and the comparison is position by position and not as a set.
/// `outfits-list-two-raw`, `outfits-list-fold-replace` and
/// `outfits-list-remove-then-add` are the three that tell the slot order apart
/// from an alphabetical one and from a remove-and-append one.
fn check_outfit_list(
    rows: &HashMap<String, HashMap<String, String>>,
    scenario: &str,
    listed: &[String],
) {
    assert_eq!(
        listed.len() as i64,
        fixture_number(rows, scenario, "outfit_count"),
        "{scenario}: outfit_count"
    );
    for (index, name) in listed.iter().enumerate() {
        assert_eq!(
            name,
            &fixture_text(rows, scenario, &format!("outfit{index}")),
            "{scenario}: outfit{index}"
        );
    }
}

/// What `GetBotTags` (1729–1734) answered, following `AppendBotTagVerdicts`:
/// the count and the tags, each row read in position. The pin answers
/// `data.Tags.ToList()` (1733) over a `HashSet<string>` (67) and Ferroan's
/// [`crate::bot::TagSet`] keeps that set's slot order, so the tags come back in
/// the order they were added and a removal frees its slot for the next add to
/// take. `LSLSystemAPI.cs` 19454 hands the list to a script element by element,
/// so the position is the observable and not a presentation detail.
fn check_tag_list(
    rows: &HashMap<String, HashMap<String, String>>,
    scenario: &str,
    tags: &[String],
) {
    assert_eq!(
        tags.len() as i64,
        fixture_number(rows, scenario, "tag_count"),
        "{scenario}: tag_count"
    );
    for (index, tag) in tags.iter().enumerate() {
        assert_eq!(
            tag,
            &fixture_text(rows, scenario, &format!("tag{index}")),
            "{scenario}: tag{index}"
        );
    }
}

/// What `GetBotsWithTag` (1736–1754) answered, following
/// `AppendBotsWithTagVerdicts`: the count, each held id's **position** in the
/// answer or -1 when the answer does not carry it, the membership flag beside
/// it, and whether the count is every bot's. `all_bots` is the session's record
/// count, which is what the pin's `BotDataCount` answers.
///
/// The position is the half that witnesses the order. Both sides draw their ids
/// per run, so membership was the only form the older reading could take and it
/// is what this check asked before Q638; `LSLSystemAPI.cs` 19466 hands the list
/// to a script element by element and a script paging the answer reads position
/// zero, so a port that answered the right ids in the wrong order passes on
/// membership alone. Both lines are asked because the pair is the point: the
/// flags say which ids came back and the positions say in what order, and
/// `bots-list-position-after-removal` is the scenario where the two disagree
/// with an append-at-the-end port.
fn check_bots_with_tag(
    rows: &HashMap<String, HashMap<String, String>>,
    scenario: &str,
    answer: &[Uuid],
    ids: &[Uuid],
    all_bots: usize,
) {
    assert_eq!(
        answer.len() as i64,
        fixture_number(rows, scenario, "answer_count"),
        "{scenario}: answer_count"
    );
    for (index, id) in ids.iter().enumerate() {
        // The same cast the count above uses: a position is a length of this
        // answer and `i64` is wider than `usize` on every target this builds for.
        let position = match answer.iter().position(|found| found == id) {
            Some(here) => here as i64,
            None => -1,
        };
        assert_eq!(
            position,
            fixture_number(rows, scenario, &format!("answer_position{index}")),
            "{scenario}: answer_position{index}"
        );
        assert_eq!(
            answer.contains(id),
            fixture_flag(rows, scenario, &format!("answer_has_id{index}")),
            "{scenario}: answer_has_id{index}"
        );
    }
    assert_eq!(
        answer.len() == all_bots,
        fixture_flag(rows, scenario, "count_equals_all_bots"),
        "{scenario}: count_equals_all_bots"
    );
}

/// What one `SaveBotOutfit` (1628–1651) call decided and what the pin's two
/// maps hold after it, following `AppendBotSaveOutfitVerdicts` (`Program.cs`)
/// key for key: the reason verbatim, the returned key against the one 323–327
/// derives from the **caller's** owner argument and the name, both maps' entry
/// counts under that caller, the two memberships, and the stored copy's tag
/// against the seat the door read. `owner` is the door's argument and not the
/// record's owner, which is the distinction the nil-caller and stranger
/// scenarios exist for.
///
/// `stored_copied_with_true` skips: it is the pin's copy-constructor flag over
/// the doubled `AvatarAppearance` (`Stubs.cs` 242–252), which Ferroan's owned
/// copy has no counterpart for, and `stored_look_tag` with
/// `stored_look_is_the_seat` witness the same copy instead — as does the whole
/// change family, which only works if the copy is the look the seat wore at the
/// save and not a live reference to it.
fn check_save_verdicts(
    rows: &HashMap<String, HashMap<String, String>>,
    scenario: &str,
    scene: &mut Scene,
    bot: Uuid,
    owner: Uuid,
    name: &str,
    verdict: &crate::npc::BotSaveOutfitVerdict,
) {
    // The (returned key zero?, pin reason) pair the verdict answers, 1630's
    // null and each refusal's literal. The two Ferroan-only verdicts carry no
    // pin reason, so a fixture comparison cannot witness them and says so.
    let (returned_zero, reason) = match verdict {
        crate::npc::BotSaveOutfitVerdict::NoName => (true, Some("No outfit name")),
        crate::npc::BotSaveOutfitVerdict::Gate => (true, Some("Bot not found or no permission")),
        crate::npc::BotSaveOutfitVerdict::NoPresence => (true, Some("Bot has no presence")),
        crate::npc::BotSaveOutfitVerdict::NoLook | crate::npc::BotSaveOutfitVerdict::PastBound => {
            panic!(
                "{scenario}: the pin's reason vocabulary carries no reason for the \
                 Ferroan-only verdict {verdict:?}"
            )
        }
        crate::npc::BotSaveOutfitVerdict::Saved(key) => (key.is_nil(), None),
    };
    assert_eq!(
        reason.unwrap_or("<null>"),
        fixture_text(rows, scenario, "reason"),
        "{scenario}: reason"
    );
    assert_eq!(
        returned_zero,
        fixture_flag(rows, scenario, "returned_zero"),
        "{scenario}: returned_zero"
    );
    let key = match verdict {
        crate::npc::BotSaveOutfitVerdict::Saved(key) => *key,
        _ => Uuid::nil(),
    };
    assert_eq!(
        !returned_zero && key == crate::bot::outfit_key(owner, name),
        fixture_flag(rows, scenario, "key_matches_outfit_key"),
        "{scenario}: key_matches_outfit_key"
    );
    {
        let outfits = scene.bots.outfits();
        assert_eq!(
            outfits.has_owner_store(owner),
            fixture_flag(rows, scenario, "owner_has_store"),
            "{scenario}: owner_has_store"
        );
        assert_eq!(
            outfits.saved_entries(owner) as i64,
            fixture_number(rows, scenario, "saved_entries"),
            "{scenario}: saved_entries"
        );
        assert_eq!(
            outfits.name_entries(owner) as i64,
            fixture_number(rows, scenario, "name_entries"),
            "{scenario}: name_entries"
        );
    }
    if returned_zero {
        // The oracle's early return: 1641–1646 never ran, the inner maps were
        // never created, and the four rows below are not in the fixture.
        return;
    }
    let seat = seat_tag(scene, bot);
    let crate::npc::BotSaveOutfitVerdict::Saved(_) = verdict else {
        panic!("{scenario}: a non-zero verdict other than Saved cannot exist")
    };
    // The two memberships, each read off the map the pin's helper reads. The
    // saved map's is asked by name and not by the returned key because the
    // store folds the name with the same [`crate::bot::outfit_key`] the key
    // equality above just tied it to, so the two queries are one query; the
    // names map's is asked by key through [`crate::bot::OutfitStore::name_has`],
    // the `names` list answering values and not witnessing the key.
    assert_eq!(
        scene.bots.outfits().appearance(owner, name).is_some(),
        fixture_flag(rows, scenario, "saved_has_the_key"),
        "{scenario}: saved_has_the_key"
    );
    assert_eq!(
        scene.bots.outfits().name_has(owner, key),
        fixture_flag(rows, scenario, "names_has_the_key"),
        "{scenario}: names_has_the_key"
    );
    let stored = scene
        .bots
        .outfits()
        .appearance(owner, name)
        .cloned()
        .expect("saved_has_the_key passed a row above");
    assert_eq!(
        look_tag(&stored.visual_params),
        fixture_text(rows, scenario, "stored_look_tag"),
        "{scenario}: stored_look_tag"
    );
    assert_eq!(
        look_tag(&stored.visual_params) == seat,
        fixture_flag(rows, scenario, "stored_look_is_the_seat"),
        "{scenario}: stored_look_is_the_seat"
    );
}

/// The reason one `ChangeBotOutfit` (1666–1691) call answered, the pin's
/// `reason ?? "<null>"` over its three branches: 1670's literal, 1684's
/// concatenation with the door's own name verbatim and unfolded, and the null
/// 1630 leaves on every path the module's dropped bool covers. The fourth,
/// `PastBound`, is Q638's bound and has no pin counterpart: no fixture scenario
/// carries a name past it, so no comparison below reaches this arm, and the
/// marker it answers is one the fixture's reason vocabulary cannot produce.
fn change_reason(verdict: &crate::npc::BotChangeOutfitVerdict) -> String {
    match verdict {
        crate::npc::BotChangeOutfitVerdict::Gate => "Bot not found or no permission".to_owned(),
        crate::npc::BotChangeOutfitVerdict::NotFound(name) => {
            format!("Outfit '{name}' not found")
        }
        crate::npc::BotChangeOutfitVerdict::PastBound => "<past bound>".to_owned(),
        crate::npc::BotChangeOutfitVerdict::Applied => "<null>".to_owned(),
    }
}

// ── the comparison ─────────────────────────────────────────────────────────────

/// Q638: every scenario the bot-outfits-tags fixture records, run through
/// Ferroan's doors over the same staging the oracle ran, each block comparing
/// every recorded verdict that has a Ferroan counterpart. The four rows the
/// module doc names skip with their reasons; nothing else in the fixture goes
/// unread.
#[test]
fn bot_outfits_tags_matches_the_bot_outfits_tags_oracle() {
    let rows = bot_outfits_tags_fixture();

    // ── SaveBotOutfit: BotManager.cs 1628–1651 ──────────────────────────────

    {
        let scenario = "save-outfit-owner";
        let (mut scene, owner, bot) = outfit_scene();
        retag(&mut scene, bot, 6);
        let verdict = save_door(&mut scene, bot, "summer", owner);
        check_gate_flags(&rows, scenario, &mut scene, bot);
        check_save_verdicts(&rows, scenario, &mut scene, bot, owner, "summer", &verdict);
        assert_eq!(
            owner_seat_tag(&scene, owner),
            fixture_text(&rows, scenario, "owner_seat_tag"),
            "{scenario}: owner_seat_tag"
        );
    }

    {
        let scenario = "save-outfit-fixed-owner-key";
        // The oracle's `NewBotWorld()` over a fixed owner: the key the door
        // returns is the one 323–327 derives, and the block carries the
        // literal, so the rig is the two-owner scenario's shape and not
        // [`outfit_scene`]'s — the owner is the fixture's own id.
        let mut scene = bare_scene();
        let owner = Uuid::from_u128(Q638_FIXED_OWNER);
        seat_owner(&mut scene, owner, 1);
        let bot = create_bot(&mut scene, bot_input(owner, Uuid::nil(), "", true)).expect("the bot");
        retag(&mut scene, bot, 6);
        let verdict = save_door(&mut scene, bot, "summer", owner);
        let reason = match &verdict {
            crate::npc::BotSaveOutfitVerdict::Saved(_) => "<null>",
            other => panic!("{scenario}: the save answered {other:?}"),
        };
        assert_eq!(
            reason,
            fixture_text(&rows, scenario, "reason"),
            "{scenario}: reason"
        );
        let crate::npc::BotSaveOutfitVerdict::Saved(key) = verdict else {
            panic!("{scenario}: the save answered a refusal")
        };
        assert_eq!(
            key.to_string(),
            fixture_text(&rows, scenario, "key"),
            "{scenario}: key"
        );
        assert_eq!(
            key == crate::bot::outfit_key(owner, "summer"),
            fixture_flag(&rows, scenario, "key_matches_outfit_key"),
            "{scenario}: key_matches_outfit_key"
        );
        assert_eq!(
            scene.bots.outfits().saved_entries(owner) as i64,
            fixture_number(&rows, scenario, "saved_entries"),
            "{scenario}: saved_entries"
        );
    }

    {
        let scenario = "save-outfit-case-fold";
        let (mut scene, owner, bot) = outfit_scene();
        let first = save_door(&mut scene, bot, "Red", owner);
        let second = save_door(&mut scene, bot, "RED", owner);
        let crate::npc::BotSaveOutfitVerdict::Saved(first) = first else {
            panic!("{scenario}: the first save answered {first:?}")
        };
        let crate::npc::BotSaveOutfitVerdict::Saved(second) = second else {
            panic!("{scenario}: the second save answered {second:?}")
        };
        assert_eq!(
            first == second && !first.is_nil(),
            fixture_flag(&rows, scenario, "fold_same_key"),
            "{scenario}: fold_same_key"
        );
        assert_eq!(
            scene.bots.outfits().saved_entries(owner) as i64,
            fixture_number(&rows, scenario, "saved_entries"),
            "{scenario}: saved_entries"
        );
        assert_eq!(
            scene.bots.outfits().name_entries(owner) as i64,
            fixture_number(&rows, scenario, "name_entries"),
            "{scenario}: name_entries"
        );
        let listed = bot_outfit_names(&mut scene, owner);
        check_outfit_list(&rows, scenario, &listed);
    }

    {
        let scenario = "save-outfit-two-names";
        let (mut scene, owner, bot) = outfit_scene();
        let summer = save_door(&mut scene, bot, "summer", owner);
        let winter = save_door(&mut scene, bot, "winter", owner);
        let crate::npc::BotSaveOutfitVerdict::Saved(summer) = summer else {
            panic!("{scenario}: the summer save answered {summer:?}")
        };
        let crate::npc::BotSaveOutfitVerdict::Saved(winter) = winter else {
            panic!("{scenario}: the winter save answered {winter:?}")
        };
        assert_eq!(
            summer != winter && !summer.is_nil() && !winter.is_nil(),
            fixture_flag(&rows, scenario, "keys_differ"),
            "{scenario}: keys_differ"
        );
        assert_eq!(
            scene.bots.outfits().saved_entries(owner) as i64,
            fixture_number(&rows, scenario, "saved_entries"),
            "{scenario}: saved_entries"
        );
        assert_eq!(
            scene.bots.outfits().name_entries(owner) as i64,
            fixture_number(&rows, scenario, "name_entries"),
            "{scenario}: name_entries"
        );
        assert_eq!(
            bot_outfit_names(&mut scene, owner).len() as i64,
            fixture_number(&rows, scenario, "listed_count"),
            "{scenario}: listed_count"
        );
    }

    {
        let scenario = "save-outfit-empty-name";
        let (mut scene, owner, bot) = outfit_scene();
        let verdict = save_door(&mut scene, bot, "", owner);
        check_save_verdicts(&rows, scenario, &mut scene, bot, owner, "", &verdict);
    }

    {
        let scenario = "save-outfit-whitespace-name";
        let (mut scene, owner, bot) = outfit_scene();
        let verdict = save_door(&mut scene, bot, " \t ", owner);
        check_save_verdicts(&rows, scenario, &mut scene, bot, owner, " \t ", &verdict);
    }

    {
        let scenario = "save-outfit-stranger";
        let (mut scene, owner, bot) = outfit_scene();
        let stranger = stranger_id();
        let verdict = save_door(&mut scene, bot, "summer", stranger);
        check_gate_flags(&rows, scenario, &mut scene, bot);
        check_save_verdicts(
            &rows, scenario, &mut scene, bot, stranger, "summer", &verdict,
        );
        assert_eq!(
            scene.bots.outfits().saved_entries(owner) as i64,
            fixture_number(&rows, scenario, "owner_entries"),
            "{scenario}: owner_entries"
        );
    }

    {
        let scenario = "save-outfit-nil-caller";
        let (mut scene, owner, bot) = outfit_scene();
        // No gate flags: the oracle records none for this scenario, and the
        // gate admits — the nil caller passes the permission half
        // (`NPCModule.cs` 482–490) and the save runs under the nil owner's key.
        let verdict = save_door(&mut scene, bot, "summer", Uuid::nil());
        check_save_verdicts(
            &rows,
            scenario,
            &mut scene,
            bot,
            Uuid::nil(),
            "summer",
            &verdict,
        );
        assert_eq!(
            scene.bots.outfits().saved_entries(owner) as i64,
            fixture_number(&rows, scenario, "owner_entries"),
            "{scenario}: owner_entries"
        );
        assert_eq!(
            bot_outfit_names(&mut scene, Uuid::nil()).len() as i64,
            fixture_number(&rows, scenario, "nil_owner_listed"),
            "{scenario}: nil_owner_listed"
        );
    }

    {
        let scenario = "save-outfit-unknown-bot";
        let (mut scene, owner, _) = outfit_scene();
        // No gate flags for the same reason the stranger's carry them and the
        // listing's do not: the oracle appends none here, and the verdict is
        // the gate's refusal over a record `GetBot` (267–274) never held.
        let ghost = ghost_id();
        let verdict = save_door(&mut scene, ghost, "summer", owner);
        check_save_verdicts(
            &rows, scenario, &mut scene, ghost, owner, "summer", &verdict,
        );
        assert_eq!(
            scene.bots.outfits().saved_entries(owner) as i64,
            fixture_number(&rows, scenario, "owner_entries"),
            "{scenario}: owner_entries"
        );
    }

    {
        let scenario = "save-outfit-after-remove";
        let (mut scene, owner, bot) = outfit_scene();
        let saved = save_door(&mut scene, bot, "summer", owner);
        assert!(
            matches!(saved, crate::npc::BotSaveOutfitVerdict::Saved(_)),
            "{scenario}: the first save answered {saved:?}"
        );
        assert!(
            remove_bot(&mut scene, bot, owner),
            "{scenario}: the remove ran"
        );
        check_gate_flags(&rows, scenario, &mut scene, bot);
        let verdict = save_door(&mut scene, bot, "summer", owner);
        check_save_verdicts(&rows, scenario, &mut scene, bot, owner, "summer", &verdict);
    }

    {
        let scenario = "save-outfit-without-presence";
        let (mut scene, owner, bot) = outfit_scene();
        drop_presence(&mut scene, bot);
        check_gate_flags(&rows, scenario, &mut scene, bot);
        let verdict = save_door(&mut scene, bot, "summer", owner);
        check_save_verdicts(&rows, scenario, &mut scene, bot, owner, "summer", &verdict);
    }

    {
        let scenario = "save-outfit-child-presence";
        let (mut scene, owner, bot) = outfit_scene();
        // The two doors' child asymmetry: `SaveBotOutfit` has no child test
        // (1634–1635 asks only that the presence exists), where the owner's
        // save refuses a child owner (1601–1606). One fixture carries the
        // pair, so the bot's half and the owner's half are staged in order.
        make_child(&mut scene, bot);
        let verdict = save_door(&mut scene, bot, "summer", owner);
        let child_saved = match &verdict {
            crate::npc::BotSaveOutfitVerdict::Saved(key) => !key.is_nil(),
            other => panic!("{scenario}: the child bot's save answered {other:?}"),
        };
        assert_eq!(
            child_saved,
            fixture_flag(&rows, scenario, "bot_child_saved"),
            "{scenario}: bot_child_saved"
        );
        assert_eq!(
            scene.bots.outfits().saved_entries(owner) as i64,
            fixture_number(&rows, scenario, "saved_entries"),
            "{scenario}: saved_entries"
        );
        make_child(&mut scene, owner);
        let answer = scene.save_outfit(owner, b"winter", "osAgentSaveAppearance");
        let SceneAnswer::ValueDelayed {
            value,
            sleep_ms,
            shout,
        } = &answer
        else {
            panic!(
                "{scenario}: the child owner's save answered {answer:?}, not the delayed refusal"
            )
        };
        assert_eq!(
            *sleep_ms, 0,
            "{scenario}: the refusal leaves the wake alone"
        );
        assert_eq!(
            value,
            &SceneValue::Key(Uuid::nil().to_string().into_bytes()),
            "{scenario}: the refusal answers the all-zeros key text"
        );
        let expected = format!(
            "Script error: osAgentSaveAppearance: {}",
            fixture_text(&rows, scenario, "owner_child_reason")
        );
        assert_eq!(
            shout.as_deref(),
            Some(expected.as_str()),
            "{scenario}: owner_child_reason"
        );
        assert_eq!(
            scene.bots.outfits().appearance(owner, "winter").is_none(),
            fixture_flag(&rows, scenario, "owner_winter_not_stored"),
            "{scenario}: owner_winter_not_stored"
        );
        assert_eq!(
            scene.bots.outfits().saved_entries(owner) as i64,
            fixture_number(&rows, scenario, "saved_entries_after"),
            "{scenario}: saved_entries_after"
        );
    }

    // ── RemoveOutfitFromDatabase: BotManager.cs 1652–1664 ────────────────────

    {
        let scenario = "remove-outfit-both-maps";
        let (mut scene, owner, bot) = outfit_scene();
        let saved = save_door(&mut scene, bot, "summer", owner);
        let crate::npc::BotSaveOutfitVerdict::Saved(key) = saved else {
            panic!("{scenario}: the save answered {saved:?}")
        };
        remove_outfit_door(&mut scene, owner, "summer");
        assert_eq!(
            scene.bots.outfits().saved_entries(owner) as i64,
            fixture_number(&rows, scenario, "saved_entries"),
            "{scenario}: saved_entries"
        );
        assert_eq!(
            scene.bots.outfits().name_entries(owner) as i64,
            fixture_number(&rows, scenario, "name_entries"),
            "{scenario}: name_entries"
        );
        // The saved map's membership is asked by the folded name — the same
        // fold the returned key came from — and the names map's by the key
        // itself, each map read separately: the two read doors each show only
        // one, and a port that emptied one and not the other fails a row here
        // that passes a single read door's scenario.
        assert_eq!(
            scene.bots.outfits().appearance(owner, "summer").is_none(),
            fixture_flag(&rows, scenario, "saved_lost_the_key"),
            "{scenario}: saved_lost_the_key"
        );
        assert_eq!(
            !scene.bots.outfits().name_has(owner, key),
            fixture_flag(&rows, scenario, "names_lost_the_key"),
            "{scenario}: names_lost_the_key"
        );
        assert_eq!(
            bot_outfit_names(&mut scene, owner).len() as i64,
            fixture_number(&rows, scenario, "listed_count"),
            "{scenario}: listed_count"
        );
        let verdict = change_door(&mut scene, bot, "summer", owner);
        assert_eq!(
            change_reason(&verdict),
            fixture_text(&rows, scenario, "change_reason"),
            "{scenario}: change_reason"
        );
    }

    {
        let scenario = "remove-outfit-unknown-name";
        let (mut scene, owner, bot) = outfit_scene();
        let saved = save_door(&mut scene, bot, "summer", owner);
        assert!(
            matches!(saved, crate::npc::BotSaveOutfitVerdict::Saved(_)),
            "{scenario}: the save answered {saved:?}"
        );
        remove_outfit_door(&mut scene, owner, "winter");
        assert_eq!(
            scene.bots.outfits().saved_entries(owner) as i64,
            fixture_number(&rows, scenario, "saved_entries"),
            "{scenario}: saved_entries"
        );
        assert_eq!(
            scene.bots.outfits().name_entries(owner) as i64,
            fixture_number(&rows, scenario, "name_entries"),
            "{scenario}: name_entries"
        );
        assert_eq!(
            scene.bots.outfits().appearance(owner, "summer").is_some(),
            fixture_flag(&rows, scenario, "summer_survives"),
            "{scenario}: summer_survives"
        );
        assert_eq!(
            bot_outfit_names(&mut scene, owner).len() as i64,
            fixture_number(&rows, scenario, "listed_count"),
            "{scenario}: listed_count"
        );
    }

    {
        let scenario = "remove-outfit-case-fold";
        let (mut scene, owner, bot) = outfit_scene();
        save_door(&mut scene, bot, "Red", owner);
        remove_outfit_door(&mut scene, owner, "red");
        assert_eq!(
            scene.bots.outfits().saved_entries(owner) as i64,
            fixture_number(&rows, scenario, "saved_entries"),
            "{scenario}: saved_entries"
        );
        assert_eq!(
            scene.bots.outfits().name_entries(owner) as i64,
            fixture_number(&rows, scenario, "name_entries"),
            "{scenario}: name_entries"
        );
        assert_eq!(
            bot_outfit_names(&mut scene, owner).len() as i64,
            fixture_number(&rows, scenario, "listed_count"),
            "{scenario}: listed_count"
        );
    }

    {
        let scenario = "remove-outfit-twice";
        let (mut scene, owner, bot) = outfit_scene();
        save_door(&mut scene, bot, "summer", owner);
        remove_outfit_door(&mut scene, owner, "summer");
        remove_outfit_door(&mut scene, owner, "summer");
        assert_eq!(
            scene.bots.outfits().saved_entries(owner) as i64,
            fixture_number(&rows, scenario, "saved_entries"),
            "{scenario}: saved_entries"
        );
        assert_eq!(
            scene.bots.outfits().name_entries(owner) as i64,
            fixture_number(&rows, scenario, "name_entries"),
            "{scenario}: name_entries"
        );
    }

    {
        let scenario = "remove-outfit-other-owner";
        let (mut scene, first, second, bot1, bot2) = two_owner_scene();
        save_door(&mut scene, bot1, "summer", first);
        save_door(&mut scene, bot2, "summer", second);
        assert_eq!(
            scene.bots.outfits().saved_entries(first) as i64,
            fixture_number(&rows, scenario, "first_entries"),
            "{scenario}: first_entries"
        );
        assert_eq!(
            scene.bots.outfits().saved_entries(second) as i64,
            fixture_number(&rows, scenario, "second_entries"),
            "{scenario}: second_entries"
        );
        remove_outfit_door(&mut scene, first, "summer");
        assert_eq!(
            scene.bots.outfits().saved_entries(first) as i64,
            fixture_number(&rows, scenario, "first_entries_after"),
            "{scenario}: first_entries_after"
        );
        assert_eq!(
            scene.bots.outfits().saved_entries(second) as i64,
            fixture_number(&rows, scenario, "second_entries_after"),
            "{scenario}: second_entries_after"
        );
        assert_eq!(
            crate::bot::outfit_key(first, "summer") != crate::bot::outfit_key(second, "summer"),
            fixture_flag(&rows, scenario, "keys_differ"),
            "{scenario}: keys_differ"
        );
    }
    // ── ChangeBotOutfit: BotManager.cs 1666–1691 ─────────────────────────────

    {
        let scenario = "change-outfit-owner";
        let (mut scene, owner, feed, recorder, bot) = witness_scene();
        retag(&mut scene, bot, 6);
        save_door(&mut scene, bot, "summer", owner);
        retag(&mut scene, bot, 7);
        let since = witness_snapshot(&recorder);
        witness_reset(&feed);
        let verdict = change_door(&mut scene, bot, "summer", owner);
        check_gate_flags(&rows, scenario, &mut scene, bot);
        assert_eq!(
            change_reason(&verdict),
            fixture_text(&rows, scenario, "reason"),
            "{scenario}: reason"
        );
        let seat = seat_tag(&mut scene, bot);
        assert_eq!(
            seat,
            fixture_text(&rows, scenario, "seat_tag"),
            "{scenario}: seat_tag"
        );
        assert_eq!(
            seat == "bot-look",
            fixture_flag(&rows, scenario, "seat_wears_the_saved_look"),
            "{scenario}: seat_wears_the_saved_look"
        );
        // The pin's `Log.Order` (7858): the attachments half from the recorder,
        // the two sends the module's chain runs after them (`NPCModule.cs`
        // 145–146) read off the feed, where Ferroan carries them as packets.
        assert_eq!(
            witness_order(&recorder, since),
            fixture_text(&rows, scenario, "call_order"),
            "{scenario}: call_order"
        );
        let kinds = packet_kinds(&feed);
        assert_eq!(
            kinds.iter().filter(|(kind, _)| *kind == 'A').count() as i64,
            fixture_number(&rows, scenario, "send_appearance_calls"),
            "{scenario}: send_appearance_calls"
        );
        // The wire beside the log: the appearance packet and the animation pack
        // that follows it (`ScenePresence.cs` 4539–4560, 4652–4665), one pair per
        // applied change to the rig's single open viewer.
        assert_eq!(
            kinds,
            vec![('A', bot.as_u128()), ('M', bot.as_u128())],
            "{scenario}: the wire kinds"
        );
        let calls = &recorded_calls(&recorder)[since..];
        assert_eq!(
            calls
                .iter()
                .filter(|(kind, _, silent)| *kind == "delete" && !*silent)
                .count() as i64,
            fixture_number(&rows, scenario, "delete_calls"),
            "{scenario}: delete_calls"
        );
        assert_eq!(
            calls.iter().filter(|(kind, _, _)| *kind == "rez").count() as i64,
            fixture_number(&rows, scenario, "rez_calls"),
            "{scenario}: rez_calls"
        );
    }

    {
        let scenario = "change-outfit-not-found";
        let (mut scene, owner, feed, recorder, bot) = witness_scene();
        save_door(&mut scene, bot, "summer", owner);
        let since = witness_snapshot(&recorder);
        witness_reset(&feed);
        let verdict = change_door(&mut scene, bot, "winter", owner);
        assert_eq!(
            change_reason(&verdict),
            fixture_text(&rows, scenario, "reason"),
            "{scenario}: reason"
        );
        assert_eq!(
            recorded_calls(&recorder).len() - since,
            fixture_number(&rows, scenario, "call_count") as usize,
            "{scenario}: call_count"
        );
        // The refusal runs no module call (7871–7872), and the feed carries the
        // send half of the same log: nothing sent is nothing on the wire.
        assert!(
            packet_kinds(&feed).is_empty(),
            "{scenario}: the refusal sends nothing"
        );
        assert_eq!(
            seat_tag(&mut scene, bot),
            fixture_text(&rows, scenario, "seat_tag"),
            "{scenario}: seat_tag"
        );
    }

    {
        let scenario = "change-outfit-stranger";
        let (mut scene, owner, bot) = outfit_scene();
        save_door(&mut scene, bot, "summer", owner);
        // No gate flags: the oracle records none for this scenario (7894–7910),
        // and the stranger's refusal leaves every state line the rig holds true.
        let verdict = change_door(&mut scene, bot, "summer", stranger_id());
        assert_eq!(
            change_reason(&verdict),
            fixture_text(&rows, scenario, "reason"),
            "{scenario}: reason"
        );
        assert_eq!(
            scene.bots.outfits().saved_entries(owner) as i64,
            fixture_number(&rows, scenario, "saved_entries"),
            "{scenario}: saved_entries"
        );
        assert_eq!(
            seat_tag(&mut scene, bot),
            fixture_text(&rows, scenario, "seat_tag"),
            "{scenario}: seat_tag"
        );
    }

    {
        let scenario = "change-outfit-nil-caller";
        let (mut scene, owner, bot) = outfit_scene();
        save_door(&mut scene, bot, "summer", owner);
        // The lookup key is the caller's too (1672–1673), so the owner's outfit
        // is not found under the nil caller — the gate admits it (NPCModule.cs
        // 482–490) and the fold misses.
        let refused = change_door(&mut scene, bot, "summer", Uuid::nil());
        assert_eq!(
            change_reason(&refused),
            fixture_text(&rows, scenario, "nil_caller_reason"),
            "{scenario}: nil_caller_reason"
        );
        save_door(&mut scene, bot, "nilout", Uuid::nil());
        // The fixture's `nil_save_reason` is the second change's reason: the
        // oracle reuses `reason` across 7926–7927, so the row records that the
        // nil caller's own save is found and applied, null reason and all.
        let applied = change_door(&mut scene, bot, "nilout", Uuid::nil());
        assert_eq!(
            change_reason(&applied),
            fixture_text(&rows, scenario, "nil_save_reason"),
            "{scenario}: nil_save_reason"
        );
        assert_eq!(
            seat_tag(&mut scene, bot),
            fixture_text(&rows, scenario, "seat_tag"),
            "{scenario}: seat_tag"
        );
        assert_eq!(
            scene.bots.outfits().saved_entries(Uuid::nil()) as i64,
            fixture_number(&rows, scenario, "saved_entries_nil_owner"),
            "{scenario}: saved_entries_nil_owner"
        );
    }

    {
        let scenario = "change-outfit-unknown-bot";
        let (mut scene, owner, _) = outfit_scene();
        // The gate refuses over a record `GetBot` (267–274) never held, and the
        // owner's store — which nothing saved into — stays empty.
        let verdict = change_door(&mut scene, ghost_id(), "summer", owner);
        assert_eq!(
            change_reason(&verdict),
            fixture_text(&rows, scenario, "reason"),
            "{scenario}: reason"
        );
        assert_eq!(
            scene.bots.outfits().saved_entries(owner) as i64,
            fixture_number(&rows, scenario, "owner_entries"),
            "{scenario}: owner_entries"
        );
    }

    {
        let scenario = "change-outfit-after-remove";
        let (mut scene, owner, bot) = outfit_scene();
        save_door(&mut scene, bot, "summer", owner);
        assert!(
            remove_bot(&mut scene, bot, owner),
            "{scenario}: the remove ran"
        );
        check_gate_flags(&rows, scenario, &mut scene, bot);
        // The remove does not touch the store (558–574), so the save still
        // stands under the owner while the door refuses over the gone record.
        let verdict = change_door(&mut scene, bot, "summer", owner);
        assert_eq!(
            change_reason(&verdict),
            fixture_text(&rows, scenario, "reason"),
            "{scenario}: reason"
        );
        assert_eq!(
            scene.bots.outfits().saved_entries(owner) as i64,
            fixture_number(&rows, scenario, "saved_entries"),
            "{scenario}: saved_entries"
        );
    }

    {
        let scenario = "change-outfit-without-presence";
        let (mut scene, owner, feed, recorder, bot) = witness_scene();
        retag(&mut scene, bot, 6);
        save_door(&mut scene, bot, "summer", owner);
        drop_presence(&mut scene, bot);
        let since = witness_snapshot(&recorder);
        witness_reset(&feed);
        let verdict = change_door(&mut scene, bot, "summer", owner);
        check_gate_flags(&rows, scenario, &mut scene, bot);
        // The door does not test the presence (1688 asks the record's scene, not
        // the presence list) and drops the module's `false` (1690), so the
        // verdict stays Applied while nothing runs: the module's own refusal
        // (`NPCModule.cs` 123–125) short-circuits before the delete, the seat
        // write and the sends.
        assert_eq!(
            change_reason(&verdict),
            fixture_text(&rows, scenario, "reason"),
            "{scenario}: reason"
        );
        assert_eq!(
            recorded_calls(&recorder).len() - since,
            fixture_number(&rows, scenario, "call_count") as usize,
            "{scenario}: call_count"
        );
        assert!(
            packet_kinds(&feed).is_empty(),
            "{scenario}: the refused module call sends nothing"
        );
        assert_eq!(
            !scene.presences.contains_key(&bot),
            fixture_flag(&rows, scenario, "presence_gone"),
            "{scenario}: presence_gone"
        );
    }

    {
        let scenario = "change-outfit-case-fold";
        let (mut scene, owner, feed, _recorder, bot) = witness_scene();
        retag(&mut scene, bot, 6);
        save_door(&mut scene, bot, "Red", owner);
        witness_reset(&feed);
        // "red" finds the entry "Red" saved (1673 via 326) and the seat wears
        // it: the fold is one query, not two.
        let verdict = change_door(&mut scene, bot, "red", owner);
        assert_eq!(
            change_reason(&verdict),
            fixture_text(&rows, scenario, "reason"),
            "{scenario}: reason"
        );
        assert_eq!(
            seat_tag(&mut scene, bot),
            fixture_text(&rows, scenario, "seat_tag"),
            "{scenario}: seat_tag"
        );
        assert_eq!(
            send_appearance_count(&feed),
            fixture_number(&rows, scenario, "send_appearance_calls"),
            "{scenario}: send_appearance_calls"
        );
    }

    {
        let scenario = "change-outfit-two-looks";
        let (mut scene, owner, feed, recorder, bot) = witness_scene();
        retag(&mut scene, bot, 4);
        save_door(&mut scene, bot, "summer", owner);
        retag(&mut scene, bot, 5);
        save_door(&mut scene, bot, "winter", owner);
        assert_eq!(
            scene.bots.outfits().saved_entries(owner) as i64,
            fixture_number(&rows, scenario, "saved_entries"),
            "{scenario}: saved_entries"
        );
        let since = witness_snapshot(&recorder);
        witness_reset(&feed);
        let winter = change_door(&mut scene, bot, "winter", owner);
        assert_eq!(
            matches!(winter, crate::npc::BotChangeOutfitVerdict::Applied),
            fixture_flag(&rows, scenario, "winter_applied"),
            "{scenario}: winter_applied"
        );
        assert_eq!(
            seat_tag(&mut scene, bot),
            fixture_text(&rows, scenario, "seat_after_winter"),
            "{scenario}: seat_after_winter"
        );
        let summer = change_door(&mut scene, bot, "summer", owner);
        assert_eq!(
            matches!(summer, crate::npc::BotChangeOutfitVerdict::Applied),
            fixture_flag(&rows, scenario, "summer_applied"),
            "{scenario}: summer_applied"
        );
        assert_eq!(
            seat_tag(&mut scene, bot),
            fixture_text(&rows, scenario, "seat_after_summer"),
            "{scenario}: seat_after_summer"
        );
        // The seat ends on the first save's look with two module runs: the copy
        // stored is the look the seat wore at the save, not a live reference to
        // the seat (8028–8032). The wire carries one appearance-and-pack pair
        // per run to the rig's single open viewer.
        let kinds = packet_kinds(&feed);
        assert_eq!(
            kinds.iter().filter(|(kind, _)| *kind == 'A').count() as i64,
            fixture_number(&rows, scenario, "send_appearance_calls"),
            "{scenario}: send_appearance_calls"
        );
        assert_eq!(
            kinds,
            vec![
                ('A', bot.as_u128()),
                ('M', bot.as_u128()),
                ('A', bot.as_u128()),
                ('M', bot.as_u128()),
            ],
            "{scenario}: the wire kinds"
        );
        let calls = &recorded_calls(&recorder)[since..];
        assert_eq!(
            calls
                .iter()
                .filter(|(kind, _, silent)| *kind == "delete" && !*silent)
                .count() as i64,
            fixture_number(&rows, scenario, "delete_calls"),
            "{scenario}: delete_calls"
        );
        assert_eq!(
            calls.iter().filter(|(kind, _, _)| *kind == "rez").count() as i64,
            fixture_number(&rows, scenario, "rez_calls"),
            "{scenario}: rez_calls"
        );
    }

    {
        let scenario = "change-outfit-child-presence";
        let (mut scene, owner, feed, recorder, bot) = witness_scene();
        retag(&mut scene, bot, 6);
        save_door(&mut scene, bot, "summer", owner);
        make_child(&mut scene, bot);
        let since = witness_snapshot(&recorder);
        witness_reset(&feed);
        // The pin's `ReferenceEquals(...Appearance, before)` (8080–8082), read
        // off the seat's `Arc`: the module refuses the child (NPCModule.cs
        // 123–125) before any write, so the look the seat holds is the same
        // object after the door as before it — the `false` dropped and the
        // reason null, the fixture records the drop and not the refusal.
        let before = scene
            .presences
            .get(&bot)
            .unwrap()
            .npc
            .as_ref()
            .unwrap()
            .look
            .clone();
        let verdict = change_door(&mut scene, bot, "summer", owner);
        assert_eq!(
            change_reason(&verdict),
            fixture_text(&rows, scenario, "reason"),
            "{scenario}: reason"
        );
        assert_eq!(
            recorded_calls(&recorder).len() - since,
            fixture_number(&rows, scenario, "call_count") as usize,
            "{scenario}: call_count"
        );
        assert!(
            packet_kinds(&feed).is_empty(),
            "{scenario}: the refused module call sends nothing"
        );
        let after = scene
            .presences
            .get(&bot)
            .unwrap()
            .npc
            .as_ref()
            .unwrap()
            .look
            .clone();
        assert_eq!(
            Arc::ptr_eq(&before, &after),
            fixture_flag(&rows, scenario, "appearance_untouched"),
            "{scenario}: appearance_untouched"
        );
    }

    // ── GetBotOutfitsByOwner: BotManager.cs 1693–1702 ────────────────────────

    {
        let scenario = "outfits-list-empty";
        let (mut scene, owner, _bot) = outfit_scene();
        let listed = bot_outfit_names(&mut scene, owner);
        check_outfit_list(&rows, scenario, &listed);
        assert_eq!(
            scene.bots.outfits().name_entries(owner) as i64,
            fixture_number(&rows, scenario, "name_entries"),
            "{scenario}: name_entries"
        );
    }

    {
        let scenario = "outfits-list-two-raw";
        let (mut scene, owner, bot) = outfit_scene();
        save_door(&mut scene, bot, "beta", owner);
        save_door(&mut scene, bot, "alpha", owner);
        // The pin answers the dictionary's slot order (1699), which over two
        // entries is the order they were saved in, and the recording now keeps
        // it raw: an ordinal sort answered a question nobody asked and hid the
        // one that was, since a script pages a search result by position
        // (`LSLSystemAPI.cs` 18841–18848).
        let listed = bot_outfit_names(&mut scene, owner);
        check_outfit_list(&rows, scenario, &listed);
    }

    {
        let scenario = "outfits-list-remove-then-add";
        let (mut scene, owner, bot) = outfit_scene();
        save_door(&mut scene, bot, "alpha", owner);
        save_door(&mut scene, bot, "beta", owner);
        save_door(&mut scene, bot, "gamma", owner);
        remove_outfit_door(&mut scene, owner, "alpha");
        save_door(&mut scene, bot, "delta", owner);
        // The removal and then the insertion, which is the scenario that tells
        // the three readings apart: the pin's dictionary frees "alpha"'s slot and
        // the next save takes it, so the answer is delta, beta, gamma where a
        // remove-and-append port answers beta, gamma, delta and an ordinal sort
        // answers beta, delta, gamma.
        let listed = bot_outfit_names(&mut scene, owner);
        check_outfit_list(&rows, scenario, &listed);
        assert_eq!(
            scene.bots.outfits().saved_entries(owner) as i64,
            fixture_number(&rows, scenario, "saved_entries"),
            "{scenario}: saved_entries"
        );
        assert_eq!(
            scene.bots.outfits().name_entries(owner) as i64,
            fixture_number(&rows, scenario, "name_entries"),
            "{scenario}: name_entries"
        );
    }

    {
        let scenario = "outfits-list-fold-replace";
        let (mut scene, owner, bot) = outfit_scene();
        save_door(&mut scene, bot, "Red", owner);
        save_door(&mut scene, bot, "red", owner);
        save_door(&mut scene, bot, "Blue", owner);
        // The fold and the last-written name (1646 overwrites, 326 folds): the
        // list carries the raw "red" in the slot the fold took, with "Blue"
        // added after it. The re-set replaces the value in place and moves no
        // entry, which is what makes the raw order "red" first and not the
        // ordinal "Blue" first.
        let listed = bot_outfit_names(&mut scene, owner);
        check_outfit_list(&rows, scenario, &listed);
        assert_eq!(
            scene.bots.outfits().saved_entries(owner) as i64,
            fixture_number(&rows, scenario, "saved_entries"),
            "{scenario}: saved_entries"
        );
    }

    {
        let scenario = "outfits-list-other-owner";
        let (mut scene, first, second, bot1, bot2) = two_owner_scene();
        save_door(&mut scene, bot1, "summer", first);
        save_door(&mut scene, bot2, "winter", second);
        remove_outfit_door(&mut scene, first, "summer");
        // The owner key is the argument (1694–1697): one owner's remove leaves
        // the other's list whole.
        assert_eq!(
            bot_outfit_names(&mut scene, first).len() as i64,
            fixture_number(&rows, scenario, "first_count"),
            "{scenario}: first_count"
        );
        assert_eq!(
            bot_outfit_names(&mut scene, second).len() as i64,
            fixture_number(&rows, scenario, "second_count"),
            "{scenario}: second_count"
        );
        assert_eq!(
            bot_outfit_names(&mut scene, second).contains(&"winter".to_owned()),
            fixture_flag(&rows, scenario, "second_keeps_winter"),
            "{scenario}: second_keeps_winter"
        );
    }
    // ── AddTagToBot / RemoveTagFromBot / BotHasTag / GetBotTags: BotManager.cs 1704–1734 ──

    {
        let scenario = "tag-add-owner";
        let (mut scene, owner, bot) = outfit_scene();
        add_tag_door(&mut scene, bot, "fast", owner);
        check_gate_flags(&rows, scenario, &mut scene, bot);
        let tags = tags_door(&mut scene, bot);
        check_tag_list(&rows, scenario, &tags);
        assert_eq!(
            has_tag_door(&mut scene, bot, "fast"),
            fixture_flag(&rows, scenario, "has_fast"),
            "{scenario}: has_fast"
        );
    }

    {
        let scenario = "tag-add-duplicate";
        let (mut scene, owner, bot) = outfit_scene();
        add_tag_door(&mut scene, bot, "fast", owner);
        add_tag_door(&mut scene, bot, "fast", owner);
        // The set is a set (67): the second add finds the tag held and adds
        // nothing, and the count stays one.
        let tags = tags_door(&mut scene, bot);
        check_tag_list(&rows, scenario, &tags);
    }

    {
        let scenario = "tag-add-stranger";
        let (mut scene, _owner, bot) = outfit_scene();
        add_tag_door(&mut scene, bot, "fast", stranger_id());
        // The gate (1710) refuses a stranger silently — the door is void with no
        // reason out — while the bot itself is untouched, so the four state
        // lines stay true and the tag set stays empty.
        check_gate_flags(&rows, scenario, &mut scene, bot);
        let tags = tags_door(&mut scene, bot);
        check_tag_list(&rows, scenario, &tags);
        assert_eq!(
            has_tag_door(&mut scene, bot, "fast"),
            fixture_flag(&rows, scenario, "has_fast"),
            "{scenario}: has_fast"
        );
    }

    {
        let scenario = "tag-add-nil-caller";
        let (mut scene, _owner, bot) = outfit_scene();
        // The nil caller passes (`NPCModule.cs` 482–490) and the tag rides.
        add_tag_door(&mut scene, bot, "fast", Uuid::nil());
        let tags = tags_door(&mut scene, bot);
        check_tag_list(&rows, scenario, &tags);
        assert_eq!(
            has_tag_door(&mut scene, bot, "fast"),
            fixture_flag(&rows, scenario, "has_fast"),
            "{scenario}: has_fast"
        );
    }

    {
        let scenario = "tag-add-unknown-bot";
        let (mut scene, _owner, _bot) = outfit_scene();
        // The unknown bot fails the record half (267–274 via 278), and the read
        // doors answer for it as they do for any bot they do not hold: false and
        // empty (1724–1725, 1730–1731). The fixture reads the flag before the
        // list, and the order is kept.
        let ghost = ghost_id();
        add_tag_door(&mut scene, ghost, "fast", stranger_id());
        assert_eq!(
            has_tag_door(&mut scene, ghost, "fast"),
            fixture_flag(&rows, scenario, "has_fast"),
            "{scenario}: has_fast"
        );
        let tags = tags_door(&mut scene, ghost);
        check_tag_list(&rows, scenario, &tags);
    }

    {
        let scenario = "tag-add-after-remove";
        let (mut scene, owner, bot) = outfit_scene();
        add_tag_door(&mut scene, bot, "fast", owner);
        assert!(
            remove_bot(&mut scene, bot, owner),
            "{scenario}: the remove ran"
        );
        check_gate_flags(&rows, scenario, &mut scene, bot);
        // The record and its set are gone (558–574 removes the record; nothing
        // carries the tags over) and the add refuses again.
        add_tag_door(&mut scene, bot, "fast", owner);
        let tags = tags_door(&mut scene, bot);
        check_tag_list(&rows, scenario, &tags);
        assert_eq!(
            has_tag_door(&mut scene, bot, "fast"),
            fixture_flag(&rows, scenario, "has_fast"),
            "{scenario}: has_fast"
        );
    }

    {
        let scenario = "tag-remove-owner";
        let (mut scene, owner, bot) = outfit_scene();
        add_tag_door(&mut scene, bot, "fast", owner);
        remove_tag_door(&mut scene, bot, "fast", owner);
        let tags = tags_door(&mut scene, bot);
        check_tag_list(&rows, scenario, &tags);
        assert_eq!(
            has_tag_door(&mut scene, bot, "fast"),
            fixture_flag(&rows, scenario, "has_fast"),
            "{scenario}: has_fast"
        );
    }

    {
        let scenario = "tag-remove-missing";
        let (mut scene, owner, bot) = outfit_scene();
        add_tag_door(&mut scene, bot, "fast", owner);
        // A tag the record does not hold removes nothing (1719: `Remove` on a
        // miss) and the tag beside it stays.
        remove_tag_door(&mut scene, bot, "quick", owner);
        let tags = tags_door(&mut scene, bot);
        check_tag_list(&rows, scenario, &tags);
        assert_eq!(
            has_tag_door(&mut scene, bot, "quick"),
            fixture_flag(&rows, scenario, "has_quick"),
            "{scenario}: has_quick"
        );
    }

    {
        let scenario = "tag-read-takes-no-caller";
        let (mut scene, owner, bot) = outfit_scene();
        add_tag_door(&mut scene, bot, "fast", owner);
        // The gate guards the remove too (1717): a stranger's remove leaves the
        // owner's tag — and the reads, which take no caller at all (1722–1727,
        // 1729–1734), still answer it. The asymmetry is the signature's: the
        // writes gate, the reads do not.
        remove_tag_door(&mut scene, bot, "fast", stranger_id());
        assert_eq!(
            has_tag_door(&mut scene, bot, "fast"),
            fixture_flag(&rows, scenario, "has_fast"),
            "{scenario}: has_fast"
        );
        let tags = tags_door(&mut scene, bot);
        check_tag_list(&rows, scenario, &tags);
    }

    {
        let scenario = "tag-remove-nil-caller";
        let (mut scene, owner, bot) = outfit_scene();
        add_tag_door(&mut scene, bot, "fast", owner);
        // The nil caller's remove passes and takes the tag.
        remove_tag_door(&mut scene, bot, "fast", Uuid::nil());
        let tags = tags_door(&mut scene, bot);
        check_tag_list(&rows, scenario, &tags);
        assert_eq!(
            has_tag_door(&mut scene, bot, "fast"),
            fixture_flag(&rows, scenario, "has_fast"),
            "{scenario}: has_fast"
        );
    }

    {
        let scenario = "tag-read-after-remove";
        let (mut scene, owner, bot) = outfit_scene();
        add_tag_door(&mut scene, bot, "fast", owner);
        assert!(
            remove_bot(&mut scene, bot, owner),
            "{scenario}: the remove ran"
        );
        // After `RemoveBot` the reads answer as for an unknown bot: false and
        // empty (1724–1725, 1730–1731).
        assert_eq!(
            has_tag_door(&mut scene, bot, "fast"),
            fixture_flag(&rows, scenario, "has_fast"),
            "{scenario}: has_fast"
        );
        let tags = tags_door(&mut scene, bot);
        check_tag_list(&rows, scenario, &tags);
    }

    {
        let scenario = "tag-get-raw";
        let (mut scene, owner, bot) = outfit_scene();
        add_tag_door(&mut scene, bot, "quick", owner);
        add_tag_door(&mut scene, bot, "alpha", owner);
        add_tag_door(&mut scene, bot, "mid", owner);
        // Three tags in the order they were added, which is the order the pin's
        // `HashSet<string>` enumerates and the order `botGetBotTags`
        // (`LSLSystemAPI.cs` 19454) hands a script. The recording kept an
        // ordinal sort until Q638; the sorted list is not what any caller sees.
        let tags = tags_door(&mut scene, bot);
        check_tag_list(&rows, scenario, &tags);
    }

    {
        let scenario = "tag-remove-then-add";
        let (mut scene, owner, bot) = outfit_scene();
        add_tag_door(&mut scene, bot, "alpha", owner);
        add_tag_door(&mut scene, bot, "beta", owner);
        add_tag_door(&mut scene, bot, "gamma", owner);
        remove_tag_door(&mut scene, bot, "alpha", owner);
        add_tag_door(&mut scene, bot, "delta", owner);
        // The same removal-then-insertion over the record's tag set: "alpha"'s
        // slot is freed and the next add takes it, so the answer is delta, beta,
        // gamma where a `Vec` that removes and pushes answers beta, gamma, delta
        // and an ordinal sort answers beta, delta, gamma.
        let tags = tags_door(&mut scene, bot);
        check_tag_list(&rows, scenario, &tags);
    }

    // ── GetBotsWithTag: BotManager.cs 1736–1754 ──────────────────────────────

    {
        let scenario = "tag-bots-with-two-of-three";
        let (mut scene, owner, bot1) = outfit_scene();
        let bot2 = create_bot(&mut scene, bot_input(owner, Uuid::nil(), "", true))
            .expect("the second bot");
        let bot3 =
            create_bot(&mut scene, bot_input(owner, Uuid::nil(), "", true)).expect("the third bot");
        add_tag_door(&mut scene, bot1, "fast", owner);
        add_tag_door(&mut scene, bot2, "fast", owner);
        add_tag_door(&mut scene, bot3, "slow", owner);
        // No gate runs and there is no caller argument at all (1736): the walk
        // reads every record and answers the two the tag matches, in the
        // dictionary's slot order — the two were created in this order and
        // nothing has been removed, so the positions are 0 and 1.
        let answer = bots_with_tag_door(&mut scene, "fast");
        check_bots_with_tag(
            &rows,
            scenario,
            &answer,
            &[bot1, bot2, bot3],
            scene.bots.record_count(),
        );
    }

    {
        let scenario = "tag-bots-with-empty-tag";
        let (mut scene, owner, bot1) = outfit_scene();
        let bot2 = create_bot(&mut scene, bot_input(owner, Uuid::nil(), "", true))
            .expect("the second bot");
        // The comment at 1738–1739 says no bot carries "" as a tag, and the door
        // can put one there — this scenario puts it there and records that the
        // empty query still answers every record, tagged or not (1740 →
        // `GetAllBots` 601–605).
        add_tag_door(&mut scene, bot1, "", owner);
        add_tag_door(&mut scene, bot2, "fast", owner);
        let answer = bots_with_tag_door(&mut scene, "");
        check_bots_with_tag(
            &rows,
            scenario,
            &answer,
            &[bot1, bot2],
            scene.bots.record_count(),
        );
    }

    {
        let scenario = "tag-bots-with-unknown-tag";
        let (mut scene, owner, bot1) = outfit_scene();
        let bot2 = create_bot(&mut scene, bot_input(owner, Uuid::nil(), "", true))
            .expect("the second bot");
        add_tag_door(&mut scene, bot1, "fast", owner);
        // A tag no bot carries answers the empty list (1742–1752 finds no
        // match), and zero is not every bot's answer while the session holds
        // bots.
        let answer = bots_with_tag_door(&mut scene, "quick");
        check_bots_with_tag(
            &rows,
            scenario,
            &answer,
            &[bot1, bot2],
            scene.bots.record_count(),
        );
    }

    {
        let scenario = "bots-list-position-after-removal";
        let (mut scene, owner, bot1) = outfit_scene();
        let bot2 = create_bot(&mut scene, bot_input(owner, Uuid::nil(), "", true))
            .expect("the second bot");
        let bot3 =
            create_bot(&mut scene, bot_input(owner, Uuid::nil(), "", true)).expect("the third bot");
        assert!(
            remove_bot(&mut scene, bot2, owner),
            "{scenario}: the remove ran"
        );
        let bot4 = create_bot(&mut scene, bot_input(owner, Uuid::nil(), "", true))
            .expect("the fourth bot");
        // The dictionary's own order after a removal and a create, which is the
        // order `GetAllBots()` (601–605) hands out and so the order the empty
        // tag's answer carries: the fourth bot took the slot `RemoveBot` (558–
        // 574) freed and answers at position one between the first and the
        // third, where a port that removes and appends answers it at position
        // two. The removed id is asked too and answers -1, which is what makes
        // the position line witness something the membership line cannot.
        let answer = bots_with_tag_door(&mut scene, "");
        check_bots_with_tag(
            &rows,
            scenario,
            &answer,
            &[bot1, bot2, bot3, bot4],
            scene.bots.record_count(),
        );
    }

    // ── RemoveBotsWithTag: BotManager.cs 1756–1776 ───────────────────────────

    {
        let scenario = "tag-remove-bots-with-owner";
        let (mut scene, owner, bot1) = outfit_scene();
        let bot2 = create_bot(&mut scene, bot_input(owner, Uuid::nil(), "", true))
            .expect("the second bot");
        // The stranger's rig: seated under the eighth marker, then a bot of its
        // own, so the owner filter (1763) has a same-tagged id it must not take.
        let stranger = stranger_id();
        seat_owner(&mut scene, stranger, 8);
        let bot3 = create_bot(&mut scene, bot_input(stranger, Uuid::nil(), "", true))
            .expect("the stranger's bot");
        let bot4 = create_bot(&mut scene, bot_input(owner, Uuid::nil(), "", true))
            .expect("the fourth bot");
        add_tag_door(&mut scene, bot1, "fast", owner);
        add_tag_door(&mut scene, bot2, "fast", owner);
        add_tag_door(&mut scene, bot3, "fast", stranger);
        let removed = remove_bots_with_tag_door(&mut scene, "fast", owner);
        // The pin's door is void (1776) and the fixture witnesses the removals
        // through the four id lines below; Ferroan's door answers the ids it
        // removed, in the order the walk answered them. That order is the
        // dictionary's slot order and not a sorted one — 1758–1772 collects
        // `foreach (var kvp in m_bots)` before any remove runs — and this
        // scenario cannot record it, because the pin answers void: its rows are
        // the four ids' `_record_gone`, `_npc_gone` and `_presence_gone` lines
        // beside `records_left`, membership and a count and no position in
        // either. The position's witness is the scenario above, which walks the
        // same dictionary through `GetAllBots()` (601–605) with the empty tag
        // and has `check_bots_with_tag` compare every `answer_position{n}`
        // against the recording — 0 for the first bot, -1 for the second it
        // removed, 2 for the third and 1 for the fourth, which took the slot
        // that removal freed. The first and the third answer in the order they
        // were made, so with nothing removed here before the walk the answer is
        // the two bots in creation order; the sorted list this asserted before
        // Q638 was the walk's order replaced by an order nobody's dictionary
        // gives.
        assert_eq!(removed, vec![bot1, bot2], "{scenario}: the removed ids");
        for (index, bot) in [bot1, bot2, bot3, bot4].into_iter().enumerate() {
            check_id_gone(&rows, scenario, &mut scene, index, bot);
        }
        // `persistence_notified` skips: the pin's notice (573) reaches a
        // `BotPersistenceManager`, and Ferroan's frame holds none of them — the
        // Q631 precedent, the row recorded at the pin and unobservable here.
        assert_eq!(
            scene.bots.record_count() as i64,
            fixture_number(&rows, scenario, "records_left"),
            "{scenario}: records_left"
        );
    }

    {
        let scenario = "tag-remove-bots-with-empty-tag";
        let (mut scene, owner, bot1) = outfit_scene();
        let bot2 = create_bot(&mut scene, bot_input(owner, Uuid::nil(), "", true))
            .expect("the second bot");
        add_tag_door(&mut scene, bot1, "", owner);
        add_tag_door(&mut scene, bot2, "fast", owner);
        let removed = remove_bots_with_tag_door(&mut scene, "", owner);
        // The literal match (1767–1768) is `Contains`, not the empty query's
        // every-bot reading: removing the "" tag takes the bot that carries it
        // and leaves the one that does not. A port that routed the empty tag to
        // `GetBotsWithTag`'s branch would take both.
        assert_eq!(removed, vec![bot1], "{scenario}: the removed ids");
        check_id_gone(&rows, scenario, &mut scene, 0, bot1);
        check_id_gone(&rows, scenario, &mut scene, 1, bot2);
        // `persistence_notified` skips for the reason the owner scenario's gives.
    }

    {
        let scenario = "tag-remove-bots-with-none";
        let (mut scene, owner, bot1) = outfit_scene();
        let bot2 = create_bot(&mut scene, bot_input(owner, Uuid::nil(), "", true))
            .expect("the second bot");
        add_tag_door(&mut scene, bot1, "fast", owner);
        let removed = remove_bots_with_tag_door(&mut scene, "slow", owner);
        // No match, nothing removed (1759–1771 fills no id and 1774–1775 removes
        // none): both bots stay and no notice runs.
        assert!(removed.is_empty(), "{scenario}: nothing is removed");
        check_id_gone(&rows, scenario, &mut scene, 0, bot1);
        check_id_gone(&rows, scenario, &mut scene, 1, bot2);
        // `persistence_notified` skips for the reason the owner scenario's gives.
        assert_eq!(
            scene.bots.record_count() as i64,
            fixture_number(&rows, scenario, "records_left"),
            "{scenario}: records_left"
        );
    }

    // ── All doors over one bot: the scenario that fails a conflated pair ──────

    {
        let scenario = "all-outfits-tags-over-one-bot";
        let (mut scene, owner, feed, _recorder, bot) = witness_scene();
        retag(&mut scene, bot, 4);
        save_door(&mut scene, bot, "summer", owner);
        retag(&mut scene, bot, 5);
        save_door(&mut scene, bot, "winter", owner);
        add_tag_door(&mut scene, bot, "quick", owner);
        add_tag_door(&mut scene, bot, "alpha", owner);
        let listed = bot_outfit_names(&mut scene, owner);
        check_outfit_list(&rows, scenario, &listed);
        let tags = tags_door(&mut scene, bot);
        check_tag_list(&rows, scenario, &tags);
        witness_reset(&feed);
        // The two changes move the seat between the two saved looks, one module
        // run each, and the wire carries one appearance-and-pack pair per run.
        let summer = change_door(&mut scene, bot, "summer", owner);
        assert_eq!(
            matches!(summer, crate::npc::BotChangeOutfitVerdict::Applied),
            fixture_flag(&rows, scenario, "summer_applied"),
            "{scenario}: summer_applied"
        );
        assert_eq!(
            seat_tag(&mut scene, bot),
            fixture_text(&rows, scenario, "seat_after_summer"),
            "{scenario}: seat_after_summer"
        );
        let winter = change_door(&mut scene, bot, "winter", owner);
        assert_eq!(
            matches!(winter, crate::npc::BotChangeOutfitVerdict::Applied),
            fixture_flag(&rows, scenario, "winter_applied"),
            "{scenario}: winter_applied"
        );
        assert_eq!(
            seat_tag(&mut scene, bot),
            fixture_text(&rows, scenario, "seat_after_winter"),
            "{scenario}: seat_after_winter"
        );
        let kinds = packet_kinds(&feed);
        assert_eq!(
            kinds.iter().filter(|(kind, _)| *kind == 'A').count() as i64,
            fixture_number(&rows, scenario, "send_appearance_calls"),
            "{scenario}: send_appearance_calls"
        );
        assert_eq!(
            kinds,
            vec![
                ('A', bot.as_u128()),
                ('M', bot.as_u128()),
                ('A', bot.as_u128()),
                ('M', bot.as_u128()),
            ],
            "{scenario}: the wire kinds"
        );
        remove_tag_door(&mut scene, bot, "alpha", owner);
        assert_eq!(
            has_tag_door(&mut scene, bot, "alpha"),
            fixture_flag(&rows, scenario, "has_alpha"),
            "{scenario}: has_alpha"
        );
        assert_eq!(
            has_tag_door(&mut scene, bot, "quick"),
            fixture_flag(&rows, scenario, "has_quick"),
            "{scenario}: has_quick"
        );
        remove_outfit_door(&mut scene, owner, "winter");
        assert_eq!(
            scene.bots.outfits().saved_entries(owner) as i64,
            fixture_number(&rows, scenario, "saved_entries"),
            "{scenario}: saved_entries"
        );
        // The removed name answers 1684's literal with the door's own name
        // verbatim, and the one beside it still applies.
        let gone = change_door(&mut scene, bot, "winter", owner);
        assert_eq!(
            change_reason(&gone),
            fixture_text(&rows, scenario, "winter_removed_reason"),
            "{scenario}: winter_removed_reason"
        );
        let still = change_door(&mut scene, bot, "summer", owner);
        assert_eq!(
            matches!(still, crate::npc::BotChangeOutfitVerdict::Applied),
            fixture_flag(&rows, scenario, "summer_still_applied"),
            "{scenario}: summer_still_applied"
        );
        // `persistence_before_remove` and `persistence_notified` skip: the pin's
        // notice (573) reaches a `BotPersistenceManager` Ferroan's frame holds
        // none of — the Q631 precedent.
        assert!(
            remove_bot(&mut scene, bot, owner),
            "{scenario}: the remove ran"
        );
        // The remove takes the record and its tags (558–574) and leaves the
        // store whole: the outfit list still answers the one save that stands.
        assert_eq!(
            has_tag_door(&mut scene, bot, "quick"),
            fixture_flag(&rows, scenario, "has_quick_after_remove"),
            "{scenario}: has_quick_after_remove"
        );
        assert_eq!(
            tags_door(&mut scene, bot).len() as i64,
            fixture_number(&rows, scenario, "tag_count_after_remove"),
            "{scenario}: tag_count_after_remove"
        );
        assert_eq!(
            bot_outfit_names(&mut scene, owner).len() as i64,
            fixture_number(&rows, scenario, "outfit_count_after_remove"),
            "{scenario}: outfit_count_after_remove"
        );
    }
}

// ── the bounds the pin reads no cap on ─────────────────────────────────────────
//
// The pin stores every tag, name, entry count and look the nine doors carry:
// `BotManager.cs` 1628–1776 reads no cap anywhere in the range. Ferroan bounds
// the four the doors grow — the tag's bytes and the set's count at the add
// door, the name, entry count and copied look's bytes at the save — and each
// refusal reports through `ferroan_diag` under its own limit id, each with its
// own file under `docs/limits/`. The tests below drive the bounds from the
// doors the bounds are charged at: the name and the tag's bytes on the caller's
// thread at the thin doors, the count and the look in the bodies, as
// `scene_bot_outfits_tags.rs`'s docs give. The documented numbers are asserted
// as literals beside the constants, so a bound that moves fails here before it
// moves a limit file's table.

/// Q638: the tag's byte bound, charged at the thin door on the caller's thread
/// and reported under `region.bot-tag-bytes`. A tag at the bound is admitted
/// and silent; one past it — in bytes, not chars, so a multibyte tag of half
/// the bound plus one char refuses — refuses the door with false before the
/// frame thread runs, and a stranger asking past the bound is refused and
/// reported the same way: the charge is the caller's, ahead of the gate.
#[test]
fn the_tag_byte_bound_is_charged_at_the_door_and_reports_it() {
    let _limits = crate::parcels::limits_lock();
    assert_eq!(
        crate::bot::BOT_TAG_BYTES,
        255,
        "the bound docs/limits/region.bot-tag-bytes.md names"
    );
    let frame = TerrainFrame::start_without_map().unwrap();
    let owner = Uuid::from_u128(0x638_A001);
    let stranger = Uuid::from_u128(0x638_A002);
    login(&frame, owner, pose_at([128.0, 128.0, 25.0]));
    let bot = frame
        .create_bot(bot_input(owner, Uuid::nil(), "", true))
        .unwrap()
        .blocking_wait()
        .unwrap()
        .expect("the bot");
    let bound = crate::bot::BOT_TAG_BYTES;
    let before = crate::parcels::limit_hits(ferroan_diag::BOT_TAG_BYTES, "refuse");
    let at_bound = "a".repeat(bound);
    assert!(
        frame
            .add_bot_tag(bot, &at_bound, owner)
            .unwrap()
            .blocking_wait()
            .unwrap(),
        "a tag at the bound is admitted"
    );
    assert_eq!(
        crate::parcels::limit_hits(ferroan_diag::BOT_TAG_BYTES, "refuse"),
        before,
        "a tag at the bound is silent"
    );
    let over = "a".repeat(bound + 1);
    assert!(
        !frame
            .add_bot_tag(bot, &over, owner)
            .unwrap()
            .blocking_wait()
            .unwrap(),
        "a tag one byte past the bound refuses the door"
    );
    assert_eq!(
        crate::parcels::limit_hits(ferroan_diag::BOT_TAG_BYTES, "refuse"),
        before + 1,
        "the refusal reports once"
    );
    let multibyte = "é".repeat(bound / 2 + 1);
    assert!(
        !frame
            .add_bot_tag(bot, &multibyte, owner)
            .unwrap()
            .blocking_wait()
            .unwrap(),
        "the bound is bytes and not chars"
    );
    assert_eq!(
        crate::parcels::limit_hits(ferroan_diag::BOT_TAG_BYTES, "refuse"),
        before + 2,
        "the multibyte refusal reports once"
    );
    assert!(
        !frame
            .add_bot_tag(bot, &over, stranger)
            .unwrap()
            .blocking_wait()
            .unwrap(),
        "a stranger's past-bound tag refuses too"
    );
    assert_eq!(
        crate::parcels::limit_hits(ferroan_diag::BOT_TAG_BYTES, "refuse"),
        before + 3,
        "the charge is the caller's and runs ahead of the gate"
    );
    let tags = frame.bot_tags(bot).unwrap().blocking_wait().unwrap();
    assert_eq!(tags, vec![at_bound], "the set holds the bound exactly");
}

/// Q638: the tag count cap, charged in the add body under
/// `region.bot-tags-per-bot`. Filling the set to the cap is silent; the
/// cap-plus-one add refuses with false and reports once; and the re-add of a
/// tag the set already holds is never refused — the contains exception in
/// [`crate::bot::tags_within_bound`], so a script that re-tags a bot at the
/// cap does not lose the add.
#[test]
fn the_tag_count_cap_refuses_past_it_and_reports_it() {
    let _limits = crate::parcels::limits_lock();
    assert_eq!(
        crate::bot::BOT_TAGS_PER_BOT,
        1024,
        "the bound docs/limits/region.bot-tags-per-bot.md names"
    );
    let (mut scene, owner, bot) = outfit_scene();
    let cap = crate::bot::BOT_TAGS_PER_BOT;
    let before = crate::parcels::limit_hits(ferroan_diag::BOT_TAGS_PER_BOT, "refuse");
    for index in 0..cap {
        assert!(
            add_tag_door(&mut scene, bot, &format!("tag-{index}"), owner),
            "tag {index} fits under the cap"
        );
    }
    assert_eq!(
        crate::parcels::limit_hits(ferroan_diag::BOT_TAGS_PER_BOT, "refuse"),
        before,
        "filling the cap is silent"
    );
    assert!(
        add_tag_door(&mut scene, bot, "tag-0", owner),
        "a re-add of a held tag is never refused, cap or not"
    );
    assert_eq!(
        crate::parcels::limit_hits(ferroan_diag::BOT_TAGS_PER_BOT, "refuse"),
        before,
        "the re-add is silent"
    );
    let over = format!("tag-{cap}");
    assert!(
        !add_tag_door(&mut scene, bot, &over, owner),
        "the cap-plus-one add refuses the door"
    );
    assert_eq!(
        crate::parcels::limit_hits(ferroan_diag::BOT_TAGS_PER_BOT, "refuse"),
        before + 1,
        "the refusal reports once"
    );
    let tags = tags_door(&mut scene, bot);
    assert_eq!(tags.len(), cap, "the set stays at the cap");
    assert!(!tags.contains(&over), "the refused tag is not kept");
}

/// Q638: the outfit name bound, charged at the thin door on the caller's
/// thread under `region.bot-outfit-name-bytes` and reported past it with
/// [`crate::npc::BotSaveOutfitVerdict::PastBound`] and the zero key — the same
/// shape Q631's create door answers its own charging with, and the same
/// ahead-of-the-gate order: a stranger asking past the bound is refused and
/// reported before the frame thread runs. The bound is bytes, so a multibyte
/// name refuses at half the bound plus one char.
#[test]
fn the_outfit_name_bound_is_charged_at_the_door_and_reports_it() {
    let _limits = crate::parcels::limits_lock();
    assert_eq!(
        crate::bot::OUTFIT_NAME_BYTES,
        255,
        "the bound docs/limits/region.bot-outfit-name-bytes.md names"
    );
    let frame = TerrainFrame::start_without_map().unwrap();
    let owner = Uuid::from_u128(0x638_C001);
    let stranger = Uuid::from_u128(0x638_C002);
    login(&frame, owner, pose_at([128.0, 128.0, 25.0]));
    let bot = frame
        .create_bot(bot_input(owner, Uuid::nil(), "", true))
        .unwrap()
        .blocking_wait()
        .unwrap()
        .expect("the bot");
    let bound = crate::bot::OUTFIT_NAME_BYTES;
    let before = crate::parcels::limit_hits(ferroan_diag::BOT_OUTFIT_NAME_BYTES, "refuse");
    let at_bound = "n".repeat(bound);
    assert!(
        matches!(
            frame
                .save_bot_outfit(bot, &at_bound, owner)
                .unwrap()
                .blocking_wait()
                .unwrap(),
            crate::npc::BotSaveOutfitVerdict::Saved(_)
        ),
        "a name at the bound saves"
    );
    assert_eq!(
        crate::parcels::limit_hits(ferroan_diag::BOT_OUTFIT_NAME_BYTES, "refuse"),
        before,
        "a name at the bound is silent"
    );
    let over = "n".repeat(bound + 1);
    assert!(
        matches!(
            frame
                .save_bot_outfit(bot, &over, owner)
                .unwrap()
                .blocking_wait()
                .unwrap(),
            crate::npc::BotSaveOutfitVerdict::PastBound
        ),
        "a name one byte past the bound refuses the door"
    );
    assert_eq!(
        crate::parcels::limit_hits(ferroan_diag::BOT_OUTFIT_NAME_BYTES, "refuse"),
        before + 1,
        "the refusal reports once"
    );
    let multibyte = "é".repeat(bound / 2 + 1);
    assert!(
        matches!(
            frame
                .save_bot_outfit(bot, &multibyte, owner)
                .unwrap()
                .blocking_wait()
                .unwrap(),
            crate::npc::BotSaveOutfitVerdict::PastBound
        ),
        "the bound is bytes and not chars"
    );
    assert_eq!(
        crate::parcels::limit_hits(ferroan_diag::BOT_OUTFIT_NAME_BYTES, "refuse"),
        before + 2,
        "the multibyte refusal reports once"
    );
    assert!(
        matches!(
            frame
                .save_bot_outfit(bot, &over, stranger)
                .unwrap()
                .blocking_wait()
                .unwrap(),
            crate::npc::BotSaveOutfitVerdict::PastBound
        ),
        "a stranger's past-bound name refuses too"
    );
    assert_eq!(
        crate::parcels::limit_hits(ferroan_diag::BOT_OUTFIT_NAME_BYTES, "refuse"),
        before + 3,
        "the charge is the caller's and runs ahead of the gate"
    );
    let listed = frame
        .bot_outfit_names(owner)
        .unwrap()
        .blocking_wait()
        .unwrap();
    assert_eq!(listed, vec![at_bound], "the list holds the bound exactly");
}

/// Q638: the entry cap, charged in the save body under
/// `region.bot-outfit-entries` — the pin grows the owner's two maps without
/// bound (1639–1647), and the cap is the class [`crate::bot::OUTFIT_ENTRIES_CAP`]
/// names. Filling to the cap is silent; the cap-plus-one save refuses with
/// `PastBound` and reports once; the held-key exception keeps a re-save of an
/// existing name silent at the cap, as the store's own docs give; and the
/// refused name is kept nowhere.
#[test]
fn the_outfit_entry_cap_refuses_the_save_past_it_and_reports_it() {
    let _limits = crate::parcels::limits_lock();
    assert_eq!(
        crate::bot::OUTFIT_ENTRIES_CAP,
        1024,
        "the bound docs/limits/region.bot-outfit-entries.md names"
    );
    let (mut scene, owner, bot) = outfit_scene();
    let cap = crate::bot::OUTFIT_ENTRIES_CAP;
    let before = crate::parcels::limit_hits(ferroan_diag::BOT_OUTFIT_ENTRIES, "refuse");
    for index in 0..cap {
        assert!(
            matches!(
                save_door(&mut scene, bot, &format!("outfit-{index}"), owner),
                crate::npc::BotSaveOutfitVerdict::Saved(_)
            ),
            "outfit {index} fits under the cap"
        );
    }
    assert_eq!(
        crate::parcels::limit_hits(ferroan_diag::BOT_OUTFIT_ENTRIES, "refuse"),
        before,
        "filling the cap is silent"
    );
    assert!(
        matches!(
            save_door(&mut scene, bot, "outfit-cap", owner),
            crate::npc::BotSaveOutfitVerdict::PastBound
        ),
        "the cap-plus-one save refuses"
    );
    assert_eq!(
        crate::parcels::limit_hits(ferroan_diag::BOT_OUTFIT_ENTRIES, "refuse"),
        before + 1,
        "the refusal reports once"
    );
    assert!(
        !scene
            .bots
            .outfits()
            .name_has(owner, crate::bot::outfit_key(owner, "outfit-cap")),
        "the refused name is kept nowhere"
    );
    assert!(
        matches!(
            save_door(&mut scene, bot, "outfit-0", owner),
            crate::npc::BotSaveOutfitVerdict::Saved(_)
        ),
        "a re-save of a held key is never refused, cap or not"
    );
    assert_eq!(
        crate::parcels::limit_hits(ferroan_diag::BOT_OUTFIT_ENTRIES, "refuse"),
        before + 1,
        "the re-save is silent"
    );
    assert_eq!(
        scene.bots.outfits().saved_entries(owner),
        cap,
        "the store stays at the cap"
    );
}

/// Q638: the saved look's byte bound, charged in the save body under
/// `region.bot-outfit-appearance-bytes` over the saturating sum of the copy's
/// two byte fields. No door can carry a past-bound look — `set_npc_appearance`
/// charges its own 1 MiB bound first (Q628) and the retag helper cannot stage
/// one — so the seat is staged directly, the one state the frame's own doors
/// cannot reach and the body's bound still guards: the look a presence carries
/// is what the save copies (1638), and a look grown past the bound by any
/// future path refuses the save rather than store a megabyte-scale copy.
#[test]
fn the_saved_look_bound_refuses_the_save_past_it_and_reports_it() {
    let _limits = crate::parcels::limits_lock();
    assert_eq!(
        crate::bot::OUTFIT_APPEARANCE_BYTES,
        1024 * 1024,
        "the bound docs/limits/region.bot-outfit-appearance-bytes.md names"
    );
    let (mut scene, owner, bot) = outfit_scene();
    let cap = crate::bot::OUTFIT_APPEARANCE_BYTES;
    let stage = |scene: &mut Scene, visual_params: Vec<u8>, texture: Vec<u8>| {
        let avatar = scene.presences.get_mut(&bot).unwrap();
        let seat = avatar.npc.as_mut().unwrap();
        seat.look = Arc::new(AvatarLook {
            outfit: Default::default(),
            first_name: "Probe".to_owned(),
            last_name: "Bot".to_owned(),
            title: String::new(),
            visual_params,
            texture,
            height: 1.8,
            hover: 0.0,
        });
    };
    let before = crate::parcels::limit_hits(ferroan_diag::BOT_OUTFIT_APPEARANCE_BYTES, "refuse");
    stage(&mut scene, vec![0; cap], Vec::new());
    assert!(
        matches!(
            save_door(&mut scene, bot, "outfit", owner),
            crate::npc::BotSaveOutfitVerdict::Saved(_)
        ),
        "a look at the bound saves"
    );
    assert_eq!(
        crate::parcels::limit_hits(ferroan_diag::BOT_OUTFIT_APPEARANCE_BYTES, "refuse"),
        before,
        "a look at the bound is silent"
    );
    stage(&mut scene, vec![0; cap + 1], Vec::new());
    assert!(
        matches!(
            save_door(&mut scene, bot, "over", owner),
            crate::npc::BotSaveOutfitVerdict::PastBound
        ),
        "a look one byte past the bound refuses"
    );
    assert_eq!(
        crate::parcels::limit_hits(ferroan_diag::BOT_OUTFIT_APPEARANCE_BYTES, "refuse"),
        before + 1,
        "the refusal reports once"
    );
    assert!(
        !scene
            .bots
            .outfits()
            .name_has(owner, crate::bot::outfit_key(owner, "over")),
        "the refused save is kept nowhere"
    );
    stage(&mut scene, vec![0; cap], vec![0; 1]);
    assert!(
        matches!(
            save_door(&mut scene, bot, "wide", owner),
            crate::npc::BotSaveOutfitVerdict::PastBound
        ),
        "the bound is the sum of the two byte fields"
    );
    assert_eq!(
        crate::parcels::limit_hits(ferroan_diag::BOT_OUTFIT_APPEARANCE_BYTES, "refuse"),
        before + 2,
        "the sum refusal reports once"
    );
    let names = bot_outfit_names(&mut scene, owner);
    assert_eq!(
        names,
        vec!["outfit".to_owned()],
        "the list holds the bound exactly"
    );
}

/// Q638: the two bounds at the six doors that only look or only remove —
/// [`TerrainFrame::remove_bot_outfit`], [`TerrainFrame::change_bot_outfit`],
/// [`TerrainFrame::remove_bot_tag`], [`TerrainFrame::bot_has_tag`],
/// [`TerrainFrame::bots_with_tag`] and [`TerrainFrame::remove_bots_with_tag`].
/// The save and the add charge the same two bounds, but they grow a store and so
/// guard what they keep; these six take the name or tag as a caller argument,
/// nothing grows, and the pin reads no cap on any of them (1652–1776). The size
/// arrives from outside, the post copies it onto the frame thread before the body
/// runs, and the walk's copy is compared against every record's set — the widest
/// of the six — so each door charges its bound on the caller's thread before the
/// copy and refuses with the answer a miss answers: `()` and `PastBound` for the
/// two names, false for the two per-bot tag doors, the empty list for the two
/// walks. Each refusal reports once under the bound's own id, and the state the
/// door was handed is untouched by all of them: the held tag still held, the
/// saved outfit still listed, the bot still alive after the pass that would have
/// removed it.
///
/// The at-bound argument is admitted silently on all six, so the guard is not one
/// byte tight; the bound is bytes and not chars, so a multibyte argument of half
/// the bound plus one char refuses as a one-byte-past argument does; and
/// `change_bot_outfit` runs the gate the pin's 1670 runs, so a stranger's
/// past-bound name answers `PastBound` and not `Gate` — the charge is ahead of
/// the gate and not behind it, which is also what keeps 1684's miss reason from
/// carrying an unbounded copy of the name on the reply.
#[test]
fn the_lookup_and_removal_doors_charge_their_bound_and_report_it() {
    let _limits = crate::parcels::limits_lock();
    let frame = TerrainFrame::start_without_map().unwrap();
    let owner = Uuid::from_u128(0x638_D001);
    let stranger = Uuid::from_u128(0x638_D002);
    login(&frame, owner, pose_at([128.0, 128.0, 25.0]));
    let bot = frame
        .create_bot(bot_input(owner, Uuid::nil(), "", true))
        .unwrap()
        .blocking_wait()
        .unwrap()
        .expect("the bot");
    let name_bound = crate::bot::OUTFIT_NAME_BYTES;
    let tag_bound = crate::bot::BOT_TAG_BYTES;
    let held_name = "n".repeat(name_bound);
    let held_tag = "t".repeat(tag_bound);
    let over_name = "n".repeat(name_bound + 1);
    let over_tag = "t".repeat(tag_bound + 1);
    let wide_name = "é".repeat(name_bound / 2 + 1);
    let wide_tag = "é".repeat(tag_bound / 2 + 1);
    assert!(
        matches!(
            frame
                .save_bot_outfit(bot, &held_name, owner)
                .unwrap()
                .blocking_wait()
                .unwrap(),
            crate::npc::BotSaveOutfitVerdict::Saved(_)
        ),
        "the outfit at the bound saves"
    );
    assert!(
        frame
            .add_bot_tag(bot, &held_tag, owner)
            .unwrap()
            .blocking_wait()
            .unwrap(),
        "the tag at the bound is held"
    );
    let names_before = crate::parcels::limit_hits(ferroan_diag::BOT_OUTFIT_NAME_BYTES, "refuse");
    let tags_before = crate::parcels::limit_hits(ferroan_diag::BOT_TAG_BYTES, "refuse");

    // The two reads that grow nothing: at the bound they answer what the held
    // state answers, and silently.
    assert!(
        frame
            .bot_has_tag(bot, &held_tag)
            .unwrap()
            .blocking_wait()
            .unwrap(),
        "a tag at the bound reads true"
    );
    assert_eq!(
        frame
            .bots_with_tag(&held_tag)
            .unwrap()
            .blocking_wait()
            .unwrap(),
        vec![bot],
        "a tag at the bound walks to its bot"
    );
    assert_eq!(
        crate::parcels::limit_hits(ferroan_diag::BOT_TAG_BYTES, "refuse"),
        tags_before,
        "the two reads at the bound are silent"
    );

    // The four past-bound arguments, each answered as its door answers a miss.
    frame
        .remove_bot_outfit(owner, &over_name)
        .unwrap()
        .blocking_wait()
        .unwrap();
    assert!(
        matches!(
            frame
                .change_bot_outfit(bot, &over_name, owner)
                .unwrap()
                .blocking_wait()
                .unwrap(),
            crate::npc::BotChangeOutfitVerdict::PastBound
        ),
        "the change door refuses a past-bound name"
    );
    assert!(
        matches!(
            frame
                .change_bot_outfit(bot, &wide_name, owner)
                .unwrap()
                .blocking_wait()
                .unwrap(),
            crate::npc::BotChangeOutfitVerdict::PastBound
        ),
        "the change door's bound is bytes and not chars"
    );
    assert!(
        matches!(
            frame
                .change_bot_outfit(bot, &over_name, stranger)
                .unwrap()
                .blocking_wait()
                .unwrap(),
            crate::npc::BotChangeOutfitVerdict::PastBound
        ),
        "a stranger's past-bound name refuses ahead of the gate"
    );
    assert_eq!(
        crate::parcels::limit_hits(ferroan_diag::BOT_OUTFIT_NAME_BYTES, "refuse"),
        names_before + 4,
        "the four name refusals report once each"
    );
    assert!(
        !frame
            .remove_bot_tag(bot, &over_tag, owner)
            .unwrap()
            .blocking_wait()
            .unwrap(),
        "the removal door refuses a past-bound tag"
    );
    assert!(
        !frame
            .remove_bot_tag(bot, &wide_tag, owner)
            .unwrap()
            .blocking_wait()
            .unwrap(),
        "the removal door's bound is bytes and not chars"
    );
    assert!(
        !frame
            .remove_bot_tag(bot, &over_tag, stranger)
            .unwrap()
            .blocking_wait()
            .unwrap(),
        "a stranger's past-bound tag refuses too"
    );
    assert!(
        !frame
            .bot_has_tag(bot, &over_tag)
            .unwrap()
            .blocking_wait()
            .unwrap(),
        "the read door refuses a past-bound tag"
    );
    assert!(
        frame
            .bots_with_tag(&over_tag)
            .unwrap()
            .blocking_wait()
            .unwrap()
            .is_empty(),
        "the walk answers the empty list a tag no record holds answers"
    );
    assert!(
        frame
            .remove_bots_with_tag(&over_tag, owner)
            .unwrap()
            .blocking_wait()
            .unwrap()
            .is_empty(),
        "the pass removes nothing rather than compare an unbounded tag"
    );
    assert_eq!(
        crate::parcels::limit_hits(ferroan_diag::BOT_TAG_BYTES, "refuse"),
        tags_before + 6,
        "the six tag refusals report once each"
    );

    // Nothing the refusals touched: the held tag is still held, the outfit is
    // still listed under its own key, and the bot survived the pass.
    assert!(
        frame
            .bot_has_tag(bot, &held_tag)
            .unwrap()
            .blocking_wait()
            .unwrap(),
        "the refused removals left the held tag alone"
    );
    assert_eq!(
        frame
            .bot_outfit_names(owner)
            .unwrap()
            .blocking_wait()
            .unwrap(),
        vec![held_name.clone()],
        "the refused removal and change left the outfit listed"
    );
    assert_eq!(
        frame.bot_tags(bot).unwrap().blocking_wait().unwrap(),
        vec![held_tag.clone()],
        "the refused pass left the bot alive with its tag"
    );
    assert!(
        matches!(
            frame
                .change_bot_outfit(bot, &held_name, owner)
                .unwrap()
                .blocking_wait()
                .unwrap(),
            crate::npc::BotChangeOutfitVerdict::Applied
        ),
        "a name at the bound changes"
    );

    // The two removals at the bound run, and silently: the tag goes and the
    // outfit goes, which is what tells the at-bound admission from a guard that
    // refuses everything.
    assert!(
        frame
            .remove_bot_tag(bot, &held_tag, owner)
            .unwrap()
            .blocking_wait()
            .unwrap(),
        "a tag at the bound removes"
    );
    assert_eq!(
        crate::parcels::limit_hits(ferroan_diag::BOT_TAG_BYTES, "refuse"),
        tags_before + 6,
        "the removal at the bound is silent"
    );
    frame
        .remove_bot_outfit(owner, &held_name)
        .unwrap()
        .blocking_wait()
        .unwrap();
    assert_eq!(
        crate::parcels::limit_hits(ferroan_diag::BOT_OUTFIT_NAME_BYTES, "refuse"),
        names_before + 4,
        "the removal at the bound is silent too"
    );
    assert!(
        frame
            .bot_outfit_names(owner)
            .unwrap()
            .blocking_wait()
            .unwrap()
            .is_empty(),
        "the outfit at the bound was removed"
    );
    assert!(
        frame
            .remove_bots_with_tag(&held_tag, owner)
            .unwrap()
            .blocking_wait()
            .unwrap()
            .is_empty(),
        "the pass finds no bot holding the removed tag"
    );
    assert_eq!(
        crate::parcels::limit_hits(ferroan_diag::BOT_TAG_BYTES, "refuse"),
        tags_before + 6,
        "the pass at the bound is silent"
    );
}

/// Q638: the save's look-less-presence arm. The pin's `GetBotSP` (317–321)
/// hands the door the seat's appearance and `sp.Appearance` is never null for a
/// seated NPC, so the fixture carries no row for this state; Ferroan's frame can
/// hold a presence with neither seat nor viewer — a state no production door
/// creates, the create seating every bot it stores — and the save refuses it
/// with [`crate::npc::BotSaveOutfitVerdict::NoLook`] rather than store an empty
/// look under a real key, the Q515 lookless arm's shape. The body leaves its
/// `log_boundary` readout under `bot.save-outfit` as that arm leaves its own;
/// the ring is global and this crate's tests run in parallel, so the test
/// asserts the verdict and the store and not the log line.
#[test]
fn the_look_less_presence_is_refused_and_stores_nothing() {
    let (mut scene, owner, bot) = outfit_scene();
    scene.presences.get_mut(&bot).unwrap().npc = None;
    let verdict = save_door(&mut scene, bot, "summer", owner);
    assert!(
        matches!(verdict, crate::npc::BotSaveOutfitVerdict::NoLook),
        "the look-less presence refused: {verdict:?}"
    );
    assert_eq!(
        scene.bots.outfits().saved_entries(owner),
        0,
        "the refusal stored nothing"
    );
    assert!(
        bot_outfit_names(&mut scene, owner).is_empty(),
        "the refusal listed nothing"
    );
}

// ── Q899 (P5.47c1): the two legs the pin's wide copy carries ──────────────────

/// One id per number, distinct from every other test's. The item and the asset
/// of one worn item are two different ids, so a copy or a read that swapped the
/// two columns reddens below instead of passing on a pair that agrees with
/// itself.
fn q899_id(n: u32) -> Uuid {
    Uuid::from_u128(u128::from(n))
}

fn q899_item(n: u32) -> crate::outfit::AppearanceItem {
    crate::outfit::AppearanceItem {
        item: q899_id(n),
        asset: q899_id(n.wrapping_add(1)),
    }
}

/// The outfit Q899's oracle records, over two that differ in exactly one
/// wearable layer and exactly one attachment record: the first and the third
/// layer are the same in both and the layer between them is not, and the
/// point-4 record is not either — beside a point-6 record both carry with its
/// item and its asset in the other order than the point-4 one, which is the
/// guard against a copy that swapped the two columns. A pair of correctly
/// ordered records would not notice that, and neither would a comparison of two
/// identical appearances.
fn recorded_outfit(shirt: u32, hud: u32) -> crate::outfit::Outfit {
    crate::outfit::Outfit {
        wearables: crate::outfit::wearable_layers(&[
            vec![q899_item(1), q899_item(2)],
            vec![q899_item(shirt)],
            vec![q899_item(4), q899_item(5)],
        ]),
        attachments: vec![
            crate::outfit::AttachmentRecord::new(4, q899_id(hud), q899_id(hud.wrapping_add(1))),
            crate::outfit::AttachmentRecord::new(6, q899_id(9), q899_id(8)),
        ],
    }
}

/// An appearance for the outfit store carrying the two legs beside the marker
/// byte — [`marked`]'s shape with an outfit in it, and the module's call input
/// the way the fixture's change family stages one.
fn wearing(marker: u8, outfit: crate::outfit::Outfit) -> crate::npc::NpcAppearance {
    crate::npc::NpcAppearance {
        outfit,
        visual_params: vec![marker],
        texture: Vec::new(),
        height: 1.8,
        hover: 0.0,
    }
}

/// What a bot's seat wears, read off the seat and not off the door that wrote
/// it, so the comparison is against the state the next door would read.
fn seated_outfit(scene: &Scene, bot: Uuid) -> crate::outfit::Outfit {
    let avatar = scene.presences.get(&bot).expect("the presence");
    let seat = avatar.npc.as_ref().expect("the NPC seat");
    seat.look.outfit.clone()
}

/// Q899's parts 1, 2 and 4 at the three doors that copy an appearance and keep
/// it: the save's [`crate::bot::look_appearance`] (`BotManager.cs` 1638, the
/// seat's look copied with the pin's `copyWearables` true), the change's read of
/// the row back through the module's appearance call (1688–1690, `NPCModule.cs`
/// 137–139) and the create from an outfit (494–505, seated by `NPCModule.cs`
/// 211's copy). Every one of the three is a copy of the pin's wide constructor
/// (`AvatarAppearance.cs` 259–275 and 291–294) over the two legs the four
/// fields the viewer packets read do not reach, and a copy that dropped
/// `outfit`, dropped one of the two legs, or reordered a layer reddens here.
///
/// The fixture cannot carry any of it. `tools/npc-oracle` compiles
/// `BotManager.cs` and `NPCModule.cs` over a doubled `AvatarAppearance`
/// (`Stubs.cs` 242–252) and records one marker byte per look, so
/// `stored_look_tag` and `stored_look_is_the_seat` witness that a copy happened
/// and not what it carried; [tools/outfit-oracle](../../../../tools/outfit-oracle/README.md)
/// witnesses the ids on the pin's own side and
/// [outfit_recording.rs](../../../../crates/ferroan-scene/tests/outfit_recording.rs)
/// on the row's, and neither runs a Ferroan door. The ids below are the
/// test's own for the reason the module's header gives for the fixture's drawn
/// ones: the oracle draws `UUID.Random()` per scenario and records no raw id.
#[test]
fn the_saved_outfit_carries_what_the_bot_wears_and_the_change_puts_it_back() {
    let (mut scene, owner, bot) = outfit_scene();
    let first = recorded_outfit(3, 6);
    let second = recorded_outfit(30, 60);
    assert!(
        set_npc_appearance(&mut scene, bot, &wearing(6, first.clone())),
        "the bot was not seated wearing the first outfit"
    );
    assert!(
        matches!(
            save_door(&mut scene, bot, "outfit-a", owner),
            crate::npc::BotSaveOutfitVerdict::Saved(_)
        ),
        "the first save did not store"
    );
    assert!(
        set_npc_appearance(&mut scene, bot, &wearing(6, second.clone())),
        "the bot was not seated wearing the second outfit"
    );
    assert!(
        matches!(
            save_door(&mut scene, bot, "outfit-b", owner),
            crate::npc::BotSaveOutfitVerdict::Saved(_)
        ),
        "the second save did not store"
    );

    // Both rows come back with the ids that went in, in order, and the two
    // differ in exactly the layer and the record that differ. The second half
    // is what makes the first able to fail: two identical looks would satisfy
    // it whatever the copy did.
    let a = scene
        .bots
        .outfits()
        .appearance(owner, "outfit-a")
        .cloned()
        .expect("the first save stored");
    let b = scene
        .bots
        .outfits()
        .appearance(owner, "outfit-b")
        .cloned()
        .expect("the second save stored");
    assert_eq!(
        a.outfit, first,
        "the first stored row lost or reordered what the bot wore"
    );
    assert_eq!(
        b.outfit, second,
        "the second stored row lost or reordered what the bot wore"
    );
    let differing_layers = (0..a.outfit.wearables.len())
        .filter(|i| a.outfit.wearables[*i] != b.outfit.wearables[*i])
        .collect::<Vec<_>>();
    assert_eq!(
        differing_layers,
        vec![1],
        "the two outfits differ in more than the layer between them"
    );
    let differing_records = (0..a.outfit.attachments.len())
        .filter(|i| a.outfit.attachments[*i] != b.outfit.attachments[*i])
        .map(|i| a.outfit.attachments[i].point)
        .collect::<Vec<_>>();
    assert_eq!(
        differing_records,
        vec![4],
        "the two outfits differ in more than the point-4 record"
    );
    assert_eq!(
        a.outfit.attachments.len(),
        2,
        "a stored row lost a record both outfits carry"
    );
    assert_eq!(
        a.outfit.attachments[1], b.outfit.attachments[1],
        "the record both outfits carry is not the same in the two rows"
    );

    // The change reads the row back and puts it on the bot, and the seat wears
    // it again.
    assert!(
        matches!(
            change_door(&mut scene, bot, "outfit-a", owner),
            crate::npc::BotChangeOutfitVerdict::Applied
        ),
        "the change did not apply"
    );
    assert_eq!(
        seated_outfit(&scene, bot),
        first,
        "the changed bot is not wearing the outfit it was changed to"
    );

    // The create from an outfit reads the same row and seats a second bot with
    // it, which is the door the pin's `CreateBotIn` reaches at 494–505.
    let cloned = create_bot(&mut scene, bot_input(owner, Uuid::nil(), "outfit-a", true))
        .expect("the bot created from the outfit");
    assert_eq!(
        seated_outfit(&scene, cloned),
        first,
        "the bot created from the outfit lost what it was created wearing"
    );
}

/// `items` worn items spread five to a layer, the most a layer holds, so the
/// count is the only thing that grows and the charge under test is the whole
/// quantity. The ids start at one and not at zero: `WearableLayers::add` is
/// the pin's `AvatarWearable.Add` and drops a nil item id (153–154), so a
/// zero-based run would build one item fewer than asked for and the count the
/// bound reads would never reach the bound.
fn worn_layers(items: usize) -> Vec<Vec<crate::outfit::AppearanceItem>> {
    let mut layers = Vec::new();
    let mut left = items;
    let mut next = 1u32;
    while left > 0 {
        let take = left.min(5);
        let mut layer = Vec::with_capacity(take);
        for _ in 0..take {
            layer.push(q899_item(next));
            next += 1;
        }
        layers.push(layer);
        left -= take;
    }
    layers
}

/// The outfit the bound test stages: `items` worn items, no attachment, and no
/// byte in either of the two fields the bound sums beside it.
fn staged_outfit(items: usize) -> crate::outfit::Outfit {
    crate::outfit::Outfit {
        wearables: crate::outfit::wearable_layers(&worn_layers(items)),
        attachments: Vec::new(),
    }
}

/// The outfit leg is inside the saved look's charge and not beside it:
/// [`crate::bot::outfit_look_within_bound`] sums the visual parameters, the
/// texture and the two legs' ids, and a copy that dropped the last term from
/// the sum would pass every other test in the tree, because the two byte fields
/// are already witnessed at this bound by
/// `the_saved_look_bound_refuses_the_save_past_it_and_reports_it`. Driven at
/// the door with both byte fields empty so the outfit alone carries the
/// quantity — at the bound, saved and silent, and one worn item past it,
/// refused, reported once and kept nowhere.
#[test]
fn the_outfit_leg_is_charged_at_the_saved_look_bound() {
    let _limits = crate::parcels::limits_lock();
    let (mut scene, owner, bot) = outfit_scene();
    let cap = crate::bot::OUTFIT_APPEARANCE_BYTES;
    // The documented number as a literal, for the reason the other two bounds'
    // pins give: the counts below derive from the constant.
    assert_eq!(
        cap,
        1024 * 1024,
        "the bound docs/limits/region.bot-outfit-appearance-bytes.md names"
    );
    // Thirty-two per worn item, and the bound is a multiple of it, so this many
    // items charge exactly the bound and one more charges thirty-two past it.
    let at_bound = cap / 32;
    // The two staged outfits, and the arithmetic that makes them the two sides
    // of the bound stated before either door runs: a count that came up short —
    // a dropped nil item, a layer that held fewer than five — would stage one
    // outfit on both sides and the test would compare the bound with itself.
    let within = staged_outfit(at_bound);
    let over = staged_outfit(at_bound + 1);
    assert_eq!(
        within.bytes(),
        u64::try_from(cap).expect("the bound fits a u64"),
        "the outfit staged at the bound does not charge the bound"
    );
    assert_eq!(
        over.bytes(),
        within.bytes() + 32,
        "the outfit staged one item past does not charge one more item"
    );
    let stage = |scene: &mut Scene, outfit: crate::outfit::Outfit| {
        let avatar = scene.presences.get_mut(&bot).unwrap();
        let seat = avatar.npc.as_mut().unwrap();
        seat.look = Arc::new(AvatarLook {
            outfit,
            first_name: "Probe".to_owned(),
            last_name: "Bot".to_owned(),
            title: String::new(),
            visual_params: Vec::new(),
            texture: Vec::new(),
            height: 1.8,
            hover: 0.0,
        });
    };
    let before = crate::parcels::limit_hits(ferroan_diag::BOT_OUTFIT_APPEARANCE_BYTES, "refuse");
    stage(&mut scene, within);
    let verdict = save_door(&mut scene, bot, "wide", owner);
    assert!(
        matches!(verdict, crate::npc::BotSaveOutfitVerdict::Saved(_)),
        "an outfit at the bound did not save: {verdict:?}"
    );
    assert_eq!(
        crate::parcels::limit_hits(ferroan_diag::BOT_OUTFIT_APPEARANCE_BYTES, "refuse"),
        before,
        "an outfit at the bound reports"
    );
    stage(&mut scene, over);
    let verdict = save_door(&mut scene, bot, "wider", owner);
    assert!(
        matches!(verdict, crate::npc::BotSaveOutfitVerdict::PastBound),
        "an outfit one item past the bound did not refuse: {verdict:?}"
    );
    assert_eq!(
        crate::parcels::limit_hits(ferroan_diag::BOT_OUTFIT_APPEARANCE_BYTES, "refuse"),
        before + 1,
        "the refusal does not report once"
    );
    assert!(
        !scene
            .bots
            .outfits()
            .name_has(owner, crate::bot::outfit_key(owner, "wider")),
        "the refused save is kept nowhere"
    );
}
