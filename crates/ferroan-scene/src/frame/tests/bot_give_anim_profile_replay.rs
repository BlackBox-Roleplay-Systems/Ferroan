// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q637's (P5.47a) bot animation and profile doors against the pin:
//! `fixtures/npc/bot-anim-profile.txt`, written by `tools/npc-oracle` from the
//! pinned `BotManager.cs`, `IBotManager.cs`, `NPCModule.cs` and `INPCModule.cs`
//! compiled as single files over the doubled `Scene`, `ScenePresence`,
//! `ScenePresenceAnimator` and `NPCAvatar` the fixture's own `doubles` row
//! names, at Pin10 `7dbaf74dd6`.
//!
//! Thirty-three scenarios in three families: the two animation doors
//! (`BotManager.cs` 1515–1524 and 1526–1535), the two profile doors (1541–1563
//! and 1565–1588), and one that runs all four over one bot. The oracle compiles
//! `BotManager.cs` and `NPCModule.cs` from the pin and not `NPCAvatar.cs`,
//! `ScenePresence.cs`, `Scene.cs` or `Animation/ScenePresenceAnimator.cs`, so a
//! block records what the **doors** decided and what they handed the doubles:
//! the gate (`GetBotWithPermission` 276–282, and its absence on the read at
//! 1570), the two ids 1523 passes, the literal `false` 1534 passes, the record's
//! four fields at 1547–1550, the NPC's two at 1559–1560 and the NPC's
//! unconditional win at 1584–1585. What those four uncompiled files do next is
//! cited in `frame/scene_bot_give_anim_profile.rs`, `npc.rs` and `animation.rs`
//! and pinned by the dedicated tests below.
//!
//! **The give has no block, and that is the fixture's one gap.** `IBotManager.cs`
//! declares no give door, nothing in the pin calls `NPCAvatar.GiveMoney`
//! (163–166), and `NPCAvatar.cs` is not compiled here, so no recording can run
//! the path. [`the_bot_give_raises_the_transfer_the_avatar_would_raise`] holds
//! its five arguments against 165 and the gate against 276–282 instead, and
//! `docs/found/Q637.md` names the gap.
//!
//! Three more things the fixture records and Ferroan cannot measure the same
//! way, each named where it sits. The animator's own call counts, because
//! `Animation/ScenePresenceAnimator.cs` is not compiled and Ferroan's set keeps
//! no counter: [`reached_animator`] reads the pin's three tests off the scene and
//! the counts are compared against that, while [`check_animation_held`] reads the
//! set itself. The about text's cut to 255 code units, which is
//! `NPCAvatar.profileAbout`'s setter (101–111) and not the door's — the double's
//! property has no setter body, so `profile-about-past-255-is-passed-whole`
//! records the whole text the door handed over and
//! [`the_about_text_is_cut_to_the_first_255_code_units`] measures Ferroan's cut
//! against 101–111. And the sequence number a bot's client answers, which is the
//! avatar's and not the set's: [`check_animation_held`] reads it off every
//! animation the set holds.

use super::*;

/// The ids this module's scenarios use, distinct from every other test's. The
/// fixture records no raw id — every drawn value is a relation — so these are
/// the test's own and not the oracle's, which draws `UUID.Random()` per scenario.
const Q637_OWNER: u128 = 0x637_0001;
const Q637_STRANGER: u128 = 0x637_0002;
const Q637_GHOST: u128 = 0x637_0003;
const Q637_IMAGE: u128 = 0x637_0004;
const Q637_ANIM: u128 = 0x637_0005;
const Q637_ANIM_TWO: u128 = 0x637_0006;
const Q637_HOST: u128 = 0x637_0007;
const Q637_THIRD: u128 = 0x637_0008;
const Q637_SEAT: u128 = 0x637_0009;
const Q637_ANIM_FOUR: u128 = 0x637_000a;

// ── the five doors, over `answer`, as [`npc_sit`] and [`npc_chat`] read theirs ──

/// `NPCAvatar.GiveMoney` (`NPCAvatar.cs` 163–166) behind `BotManager`'s gate,
/// through the frame's own dispatch arm.
fn give_door(
    scene: &mut Scene,
    bot: Uuid,
    target: Uuid,
    amount: i32,
    owner: Uuid,
) -> crate::npc::BotGiveVerdict {
    let (reply, done) = pending();
    assert!(answer(
        Request::BotGiveMoney {
            bot,
            target,
            amount,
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

/// `BotManager.StartBotAnimation` (`BotManager.cs` 1515–1524) through the
/// dispatch arm. The pin's third argument, `animName` (1515), is declared and
/// never read, so Ferroan's door does not take it.
fn start_door(scene: &mut Scene, bot: Uuid, animation: Uuid, host: Uuid, owner: Uuid) -> bool {
    let (reply, done) = pending();
    assert!(answer(
        Request::StartBotAnimation {
            bot,
            animation,
            host,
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

/// `BotManager.StopBotAnimation` (`BotManager.cs` 1526–1535) through the
/// dispatch arm, with the pin's literal `false` flag (1534).
fn stop_door(scene: &mut Scene, bot: Uuid, animation: Uuid, owner: Uuid) -> bool {
    let (reply, done) = pending();
    assert!(answer(
        Request::StopBotAnimation {
            bot,
            animation,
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

/// `BotManager.SitBotOnObject` (`BotManager.cs` 1470–1477) through the dispatch
/// arm — Q636's door, and the seat the observer-pack test below sits the bot on.
/// The answer is whether the door ran and not whether the module found the
/// presence, so a test that needs the seat actually taken reads `sitting_on`
/// back as well.
fn sit_bot_door(scene: &mut Scene, bot: Uuid, part: Uuid, owner: Uuid) -> bool {
    let (reply, done) = pending();
    assert!(answer(
        Request::SitBotOnObject {
            bot,
            part,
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

/// `BotManager.SetBotProfile` (`BotManager.cs` 1541–1563) through the dispatch
/// arm. Each `None` is the pin's null argument, which leaves its field as it
/// was. The bound is `TerrainFrame::set_bot_profile`'s and not this arm's, so a
/// text past it arrives here whole, as at the pin, which reads no cap.
fn set_door(
    scene: &mut Scene,
    bot: Uuid,
    about: Option<&str>,
    email: Option<&str>,
    image: Option<Uuid>,
    url: Option<&str>,
    owner: Uuid,
) -> bool {
    let (reply, done) = pending();
    assert!(answer(
        Request::SetBotProfile {
            bot,
            about: about.map(str::to_owned),
            email: email.map(str::to_owned),
            image,
            url: url.map(str::to_owned),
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

/// `BotManager.GetBotProfile` (`BotManager.cs` 1565–1588) through the dispatch
/// arm. The door takes no caller, as the pin's method does.
fn read_door(scene: &mut Scene, bot: Uuid) -> crate::npc::BotProfileRead {
    let (reply, done) = pending();
    assert!(answer(
        Request::GetBotProfile { bot, reply },
        scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    done.blocking_wait().unwrap()
}

/// `BotManager.RemoveBot` (558–574), which Q631's row owns and the after-remove
/// scenarios need. Named for the door and not for the rig: `frame.rs`'s own test
/// helper carries the same name over the same request, and a glob import would
/// otherwise bind it here.
fn remove_bot_door(scene: &mut Scene, bot: Uuid, caller: Uuid) -> bool {
    let (reply, done) = pending();
    assert!(answer(
        Request::RemoveBot { bot, caller, reply },
        scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    done.blocking_wait().unwrap()
}

// ── the rig ───────────────────────────────────────────────────────────────────

/// A bare scene with an owner seated and one bot created for it, the shape
/// `BotActionsScene` (`Program.cs`) builds and every Q636 scenario runs over:
/// the same seat, the position [`bot_input`] carries, and the record
/// `create_bot` stores with the module's NPC entry beside it.
fn profile_scene() -> (Scene, Uuid, Uuid) {
    let mut scene = bare_scene();
    let owner = Uuid::from_u128(Q637_OWNER);
    seat_owner(&mut scene, owner, 1);
    let bot = create_bot(&mut scene, bot_input(owner, Uuid::nil(), "", true)).expect("the bot");
    (scene, owner, bot)
}

/// The animations the bot's animator holds besides its default, in the order
/// they were added.
fn bot_animations(scene: &Scene, bot: Uuid) -> Vec<crate::animation::Anim> {
    scene
        .presences
        .get(&bot)
        .map(|avatar| avatar.body.animator().animations().others().to_vec())
        .unwrap_or_default()
}

/// The bot's default animation, or `None` where the scene holds no presence.
fn bot_default(scene: &Scene, bot: Uuid) -> Option<crate::animation::Anim> {
    scene
        .presences
        .get(&bot)
        .map(|avatar| avatar.body.animator().animations().default_animation())
}

/// The `STAND` default a new set holds, sequence 1 and no object.
/// [`crate::animation::Anim`]'s own `STANDING` is private to its module, so the
/// three fields are the rig's copy of it and [`crate::animation::STAND`] is the
/// pin's.
fn standing_anim() -> crate::animation::Anim {
    crate::animation::Anim {
        animation: crate::animation::STAND,
        sequence: 1,
        object_id: Uuid::nil(),
    }
}

/// `sp.IsChildAgent = true`, the condition the animator's own guard reads
/// (`ScenePresenceAnimator.cs` 83–84 for the add, 124–125 for the remove). The
/// door above it does not test the flag; Ferroan's body does, in both wrappers,
/// and this is the flag the fixture's `presence_is_child` line describes.
fn make_child(scene: &mut Scene, bot: Uuid) {
    let Some(avatar) = scene.presences.get_mut(&bot) else {
        panic!("the scenario has no presence to make a child");
    };
    avatar.body.set_child(true);
}

/// The scene's own removal of the presence, which stands in for the oracle's
/// `Scene.RemoveClient(bot, false)`: the session still holds the record and the
/// gate still admits, and `GetBotSP` (317–321) answers null so the animator is
/// never reached.
fn drop_presence(scene: &mut Scene, bot: Uuid) {
    scene.presences.remove(&bot);
}

/// The stranger and the ghost, as functions and not as constants read inline, so
/// the comparison and the dedicated tests below agree on which is which.
fn stranger_id() -> Uuid {
    Uuid::from_u128(Q637_STRANGER)
}

/// An id the session never held: `GetBot` (267–274) answers null for it at 271.
fn ghost_id() -> Uuid {
    Uuid::from_u128(Q637_GHOST)
}

// ── the fixture ───────────────────────────────────────────────────────────────

/// The bot-anim-profile fixture, parsed into one row map per scenario, as
/// [`bot_actions_fixture`] reads the bot-actions one's.
fn bot_anim_profile_fixture() -> HashMap<String, HashMap<String, String>> {
    let table = include_str!("../../../../../fixtures/npc/bot-anim-profile.txt");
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
        "anim-start-owner",
        "anim-start-two-animations",
        "anim-start-host-is-zero",
        "anim-start-anim-id-is-zero",
        "anim-start-without-presence",
        "anim-start-child-presence",
        "anim-start-stranger",
        "anim-start-nil-caller",
        "anim-start-unknown-bot",
        "anim-start-after-remove",
        "anim-stop-owner",
        "anim-stop-without-start",
        "anim-stop-without-presence",
        "anim-stop-child-presence",
        "anim-stop-stranger",
        "anim-stop-unknown-bot",
        "anim-stop-after-remove",
        "profile-set-all-owner",
        "profile-set-about-only",
        "profile-set-image-only",
        "profile-write-stranger",
        "profile-write-nil-caller",
        "profile-write-unknown-bot",
        "profile-write-after-remove",
        "profile-read-never-set",
        "profile-read-stranger-caller",
        "profile-read-unknown-bot",
        "profile-read-after-remove",
        "profile-about-past-255-is-passed-whole",
        "profile-about-non-ascii-past-255",
        "profile-read-lets-the-npc-about-win",
        "profile-read-lets-an-empty-npc-win",
        "all-four-over-one-bot",
    ] {
        assert!(rows.contains_key(required), "the fixture lost {required}");
    }
    rows
}

/// A line the two store-versus-store scenarios carry beside the family's own.
/// Read through the row map and not through [`fixture_flag`], because the other
/// twenty-nine blocks do not carry it and that reader panics on a missing key.
fn check_extra_flag(
    rows: &HashMap<String, HashMap<String, String>>,
    scenario: &str,
    key: &str,
    expected: bool,
) {
    match rows[scenario].get(key) {
        Some(value) => assert_eq!(*value, expected.to_string(), "{scenario}: {key}"),
        None => panic!("{scenario}: the fixture lost {key}"),
    }
}

// ── what the doors decided, read off the fixture ──────────────────────────────

/// The four state lines every scenario in both families records, read off the
/// scene the doors were driven over. `asked` is the id the order named, which is
/// not the bot's in the two unknown-id scenarios.
///
/// As Q636's does, `record_present` and `is_bot` are the pin's two reads of one
/// dictionary (`GetBot` 267–274 and `IsBot` 576–580) and Ferroan has one answer
/// for both; saying so is the point, since a gate keyed on the NPC record alone
/// would pass a stranger scenario and fail these.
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

/// The fifth line the animation family carries and the profile family does not:
/// whether the presence the doors resolved is a child, which is the condition
/// the animator's own guard reads (83–84, 124–125).
fn check_child_flag(
    rows: &HashMap<String, HashMap<String, String>>,
    scenario: &str,
    scene: &Scene,
    asked: Uuid,
) {
    let child = scene
        .presences
        .get(&asked)
        .is_some_and(|avatar| avatar.body.is_child());
    assert_eq!(
        fixture_flag(rows, scenario, "presence_is_child"),
        child,
        "{scenario}: presence_is_child"
    );
}

/// Whether a door reached the animator at all: the gate admitted — the door's
/// answer is the gate's, and `false` is the only answer a refusal gives — the
/// scene held the presence, and the presence was not a child. Those are the
/// pin's own three tests, at 1518–1523 and 1529–1534 over
/// `ScenePresenceAnimator.cs` 83–84 and 124–125, read off the scene the door ran
/// over and not off what the test intended.
///
/// Ferroan keeps no call counter and the real animator is not compiled here, so
/// this is the evidence on its side and the fixture's two counts are compared
/// against it by [`check_animation_calls`].
fn reached_animator(scene: &Scene, bot: Uuid, ran: bool) -> bool {
    ran && scene
        .presences
        .get(&bot)
        .is_some_and(|a| !a.body.is_child())
}

/// The animation family's call lines. `added` and `removed` are the counts
/// [`reached_animator`] gave for the doors the scenario ran, and every flag the
/// fixture draws from the double's log is asserted against what the pin's own
/// door passed: the order's animation id and host at 1523, and the literal
/// `false` at 1534, whose doc at 118–121 resets the default to `STAND` where a
/// `true` would remove it entirely.
///
/// What those lines cannot do is see into Ferroan's set, because the double
/// records calls and not a set — nothing was ever taken out of its `Added` list,
/// so a stop scenario still reads one add there. [`check_animation_held`] is the
/// half that does, and the two together are the family.
fn check_animation_calls(
    rows: &HashMap<String, HashMap<String, String>>,
    scenario: &str,
    added: usize,
    removed: usize,
) {
    let flag = |key: &str| fixture_flag(rows, scenario, key);
    assert_eq!(
        fixture_number(rows, scenario, "anim_added_calls"),
        i64::try_from(added).expect("the count fits"),
        "{scenario}: anim_added_calls"
    );
    assert_eq!(
        fixture_number(rows, scenario, "anim_removed_calls"),
        i64::try_from(removed).expect("the count fits"),
        "{scenario}: anim_removed_calls"
    );
    for index in 0..added {
        assert!(
            flag(&format!("anim_added{index}_is_the_order_id")),
            "{scenario}: add {index} carried the order's animation id (1523)"
        );
        assert!(
            flag(&format!("anim_added{index}_host_is_the_order_host")),
            "{scenario}: add {index} carried the order's host (1523)"
        );
    }
    for index in 0..removed {
        assert!(
            flag(&format!("anim_removed{index}_is_the_order_id")),
            "{scenario}: remove {index} carried the order's animation id (1534)"
        );
        assert!(
            flag(&format!("anim_removed{index}_reset_is_false")),
            "{scenario}: remove {index} carried the literal false (1534)"
        );
    }
    assert!(
        flag("anim_added_all_in_order"),
        "{scenario}: the adds are in the order the doors ran"
    );
    assert!(
        flag("anim_removed_all_in_order"),
        "{scenario}: the removes are in the order the doors ran"
    );
    // Emitted only where an add landed (`if (added.Count > 0)`), so its absence
    // is the fixture saying no host was ever recorded and its presence is the
    // line that tells a swapped pair of arguments at 1523 apart from a right one.
    if added > 0 {
        assert!(
            flag("anim_host_differs_from_the_anim_id"),
            "{scenario}: the host is told apart from the animation, so a port \
             that swapped the two arguments at 1523 fails this line"
        );
    } else {
        assert!(
            !rows[scenario].contains_key("anim_host_differs_from_the_anim_id"),
            "{scenario}: no add landed, so the fixture recorded no host"
        );
    }
}

/// What Ferroan's animator holds after the scenario's doors ran: the same list
/// of `(animation, host)` pairs the orders named, in the order they were added,
/// and each carrying the sequence number a bot's client answers.
///
/// This is the strong half of the animation family. The double's log says a call
/// happened; the set says what the frame kept, so a port that dropped the host,
/// swapped the two arguments at 1523, took the number from the script counter
/// instead of the constant, or added where the set should refuse, fails here and
/// not only in a count.
fn check_animation_held(scenario: &str, scene: &Scene, bot: Uuid, expected: &[(Uuid, Uuid)]) {
    let held = bot_animations(scene, bot);
    assert_eq!(
        held.len(),
        expected.len(),
        "{scenario}: the set holds what the doors left"
    );
    for (index, (animation, host)) in expected.iter().enumerate() {
        assert_eq!(held[index].animation, *animation, "{scenario}: add {index}");
        assert_eq!(
            held[index].object_id, *host,
            "{scenario}: add {index}'s host"
        );
        // `NPCAvatar.NextAnimationSequenceNumber` (654–658) answers the literal
        // 1 and its setter does nothing, so every animation a bot adds carries
        // 1 in the pack and nothing is spent from the counter a real avatar's
        // climbs (`Animator::add_scripted`, Q476). The fixture cannot record it:
        // the number is the avatar's and the avatar is not compiled.
        assert_eq!(
            held[index].sequence, 1,
            "{scenario}: add {index} carries the sequence a bot's client answers"
        );
    }
}

/// The profile family's lines against what the two stores hold and what a read
/// answered. `order` is what the scenario asked the write door for — the four
/// values `AppendBotProfileVerdicts` was handed — and for a scenario that asked
/// nothing it is the pin's initials (1568–1569 over 69–72).
///
/// An absent store reads `-1` and not `0`, as the fixture's appender does
/// (`hasData ? ….Length : -1`), because `0` would say a record holds an empty
/// text where there is no record at all.
///
/// `cut` is the one flag the fixture cannot carry, and it is `true` for exactly
/// the two scenarios whose about text runs past 255 code units. The cut is
/// `NPCAvatar.profileAbout`'s setter (`NPCAvatar.cs` 101–111), `NPCAvatar.cs` is
/// not compiled into the oracle, and the double's property has no setter body,
/// so those two blocks record the door's pass-through whole where Ferroan's
/// module record holds the cut. The five keys that compare a text against the
/// module's copy are then not compared and the divergence is asserted at the end
/// of this function from both sides.
fn check_profile_calls(
    rows: &HashMap<String, HashMap<String, String>>,
    scenario: &str,
    scene: &mut Scene,
    asked: Uuid,
    read: &crate::npc::BotProfileRead,
    order: (&str, &str, Uuid, &str),
    cut: bool,
) {
    let flag = |key: &str| fixture_flag(rows, scenario, key);
    let number = |key: &str| fixture_number(rows, scenario, key);
    let (about, email, image, url) = order;
    let cut_moves = |key: &str| {
        cut && matches!(
            key,
            "profile_about_matches_order"
                | "profile_about_length"
                | "npc_about_matches_order"
                | "npc_about_length"
                | "record_and_npc_agree_on_about"
        )
    };

    // 1568–1571: the three empty strings and the zero id are in the outs before
    // the first return, so a read that answers false still answers the initials.
    let (answered, got) = match read {
        crate::npc::BotProfileRead::Unknown => (
            false,
            (String::new(), String::new(), Uuid::nil(), String::new()),
        ),
        crate::npc::BotProfileRead::Found(profile) => (
            true,
            (
                profile.about_text.clone(),
                profile.email.clone(),
                profile.image_id,
                profile.profile_url.clone(),
            ),
        ),
    };
    let (got_about, got_email, got_image, got_url) = &got;
    assert_eq!(
        flag("profile_returns"),
        answered,
        "{scenario}: profile_returns"
    );
    if !cut_moves("profile_about_matches_order") {
        assert_eq!(
            flag("profile_about_matches_order"),
            got_about == about,
            "{scenario}: profile_about_matches_order"
        );
    }
    assert_eq!(
        flag("profile_email_matches_order"),
        got_email == email,
        "{scenario}: profile_email_matches_order"
    );
    assert_eq!(
        flag("profile_image_matches_order"),
        *got_image == image,
        "{scenario}: profile_image_matches_order"
    );
    assert_eq!(
        flag("profile_url_matches_order"),
        got_url == url,
        "{scenario}: profile_url_matches_order"
    );
    assert_eq!(
        flag("profile_about_is_empty"),
        got_about.is_empty(),
        "{scenario}: profile_about_is_empty"
    );
    assert_eq!(
        flag("profile_email_is_empty"),
        got_email.is_empty(),
        "{scenario}: profile_email_is_empty"
    );
    assert_eq!(
        flag("profile_url_is_empty"),
        got_url.is_empty(),
        "{scenario}: profile_url_is_empty"
    );
    assert_eq!(
        flag("profile_image_is_zero"),
        got_image.is_nil(),
        "{scenario}: profile_image_is_zero"
    );
    // C#'s `String.Length` counts UTF-16 code units, so the comparison is in the
    // same unit and not in bytes or in `char`s.
    if !cut_moves("profile_about_length") {
        assert_eq!(
            number("profile_about_length"),
            i64::try_from(got_about.encode_utf16().count()).expect("the count fits"),
            "{scenario}: profile_about_length"
        );
    }

    let record = bot_state(scene, asked);
    let has_data = record.is_some();
    assert_eq!(
        flag("data_about_matches_order"),
        has_data && record.as_ref().is_some_and(|r| r.about_text == about),
        "{scenario}: data_about_matches_order"
    );
    assert_eq!(
        flag("data_email_matches_order"),
        has_data && record.as_ref().is_some_and(|r| r.email == email),
        "{scenario}: data_email_matches_order"
    );
    assert_eq!(
        flag("data_image_matches_order"),
        has_data && record.as_ref().is_some_and(|r| r.image_id == image),
        "{scenario}: data_image_matches_order"
    );
    assert_eq!(
        flag("data_url_matches_order"),
        has_data && record.as_ref().is_some_and(|r| r.profile_url == url),
        "{scenario}: data_url_matches_order"
    );
    assert_eq!(
        number("data_about_length"),
        match record.as_ref() {
            Some(record) =>
                i64::try_from(record.about_text.encode_utf16().count()).expect("the count fits"),
            None => -1,
        },
        "{scenario}: data_about_length"
    );

    let npc = scene.npcs.get(&asked);
    let has_npc = npc.is_some();
    if !cut_moves("npc_about_matches_order") {
        assert_eq!(
            flag("npc_about_matches_order"),
            has_npc && npc.is_some_and(|r| r.profile_about == about),
            "{scenario}: npc_about_matches_order"
        );
    }
    assert_eq!(
        flag("npc_image_matches_order"),
        has_npc && npc.is_some_and(|r| r.profile_image == image),
        "{scenario}: npc_image_matches_order"
    );
    assert_eq!(
        flag("npc_about_is_empty"),
        has_npc && npc.is_some_and(|r| r.profile_about.is_empty()),
        "{scenario}: npc_about_is_empty"
    );
    assert_eq!(
        flag("npc_image_is_zero"),
        has_npc && npc.is_some_and(|r| r.profile_image.is_nil()),
        "{scenario}: npc_image_is_zero"
    );
    if !cut_moves("npc_about_length") {
        assert_eq!(
            number("npc_about_length"),
            match npc {
                Some(record) => i64::try_from(record.profile_about.encode_utf16().count())
                    .expect("the count fits"),
                None => -1,
            },
            "{scenario}: npc_about_length"
        );
    }
    if !cut_moves("record_and_npc_agree_on_about") {
        assert_eq!(
            flag("record_and_npc_agree_on_about"),
            has_data
                && has_npc
                && record
                    .as_ref()
                    .is_some_and(|r| npc.is_some_and(|n| r.about_text == n.profile_about)),
            "{scenario}: record_and_npc_agree_on_about"
        );
    }
    assert_eq!(
        flag("record_and_npc_agree_on_image"),
        has_data
            && has_npc
            && record
                .as_ref()
                .is_some_and(|r| npc.is_some_and(|n| r.image_id == n.profile_image)),
        "{scenario}: record_and_npc_agree_on_image"
    );

    if cut {
        // The divergence, held from both sides. The fixture's three about-text
        // lengths are the pin's pass-through: the cut is `NPCAvatar.profileAbout`'s
        // setter (101–111), `NPCAvatar.cs` is not compiled here, and so the double's
        // property has no setter body and the door hands the whole text over. The
        // session's record is not cut and is checked unguarded above (1547 writes it
        // whole). What Ferroan does with the text the setter would have cut is
        // asserted here, and measured on its own at
        // [`the_about_text_is_cut_to_the_first_255_code_units`].
        let units = i64::try_from(about.encode_utf16().count()).expect("the count fits");
        let cap = i64::try_from(crate::npc::PROFILE_ABOUT_CHARACTERS).expect("the count fits");
        assert!(
            units > cap,
            "{scenario}: the text is past the cut, which is what makes this block run"
        );
        assert_eq!(
            number("profile_about_length"),
            units,
            "{scenario}: the fixture records the pin's pass-through"
        );
        assert_eq!(
            number("npc_about_length"),
            units,
            "{scenario}: and the pin's module record too"
        );
        assert_eq!(
            i64::try_from(npc.map_or(0, |record| record.profile_about.encode_utf16().count()))
                .expect("the count fits"),
            cap,
            "{scenario}: while Ferroan's module record holds the first 255 code units"
        );
        assert_ne!(
            got_about.encode_utf16().count(),
            about.encode_utf16().count(),
            "{scenario}: and the read answers the cut one over the record's (1584)"
        );
    }
}

/// The four gate outcomes the refusal scenarios run, as one value so a table of
/// them reads as one list and not as four.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// `CheckPermissions` answered false (462–465 over the private half at
    /// 482–486): the door ran and nothing reached the animator or the stores.
    Refused,
    /// The private half admitted a zero caller (484) or the owner (485).
    Admitted,
    /// An id the session never held: `GetBot` answered null at 271.
    Unknown,
    /// `RemoveBot` (558–574) took the record and the presence with it.
    Removed,
}

// ── the comparison ────────────────────────────────────────────────────────────

/// Q637: the bot-anim-profile fixture, compared. The oracle compiles the pinned
/// `BotManager.cs` and `NPCModule.cs` as single files over the doubled scene its
/// own `doubles` row names, so it records what the four doors decided: the gate
/// (276–282 over 451–467 and 482–486, and its absence at 1570), the two ids
/// 1523 passes, the literal `false` 1534 passes, the record's four fields at
/// 1547–1550, the NPC's two at 1559–1560 and the NPC's unconditional win at
/// 1584–1585.
///
/// The family is worth reading together for the reason Q636's is: the gate is
/// repeated per door on purpose, and a port that lifted it into one helper and
/// dropped it from the stop would pass a shared gate test and fail its own. The
/// read is the one door with no gate, and `profile-write-stranger` against
/// `profile-read-stranger-caller` is the whole of that asymmetry.
#[test]
fn bot_anim_profile_matches_the_bot_anim_profile_oracle() {
    let rows = bot_anim_profile_fixture();
    let anim = Uuid::from_u128(Q637_ANIM);
    let second = Uuid::from_u128(Q637_ANIM_TWO);
    let host = Uuid::from_u128(Q637_HOST);
    let image = Uuid::from_u128(Q637_IMAGE);
    let stranger = stranger_id();
    let ghost = ghost_id();

    // --- animation: the owner's own orders ------------------------------------

    {
        let scenario = "anim-start-owner";
        let (mut scene, owner, bot) = profile_scene();
        let ran = start_door(&mut scene, bot, anim, host, owner);
        check_gate_flags(&rows, scenario, &mut scene, bot);
        check_child_flag(&rows, scenario, &scene, bot);
        check_animation_calls(
            &rows,
            scenario,
            usize::from(reached_animator(&scene, bot, ran)),
            0,
        );
        check_animation_held(scenario, &scene, bot, &[(anim, host)]);
    }

    // Two animations in call order, and the pair that tells a swapped host or a
    // dropped second add apart from one that landed both.
    {
        let scenario = "anim-start-two-animations";
        let (mut scene, owner, bot) = profile_scene();
        let first = start_door(&mut scene, bot, anim, host, owner);
        let again = start_door(&mut scene, bot, second, host, owner);
        check_gate_flags(&rows, scenario, &mut scene, bot);
        check_child_flag(&rows, scenario, &scene, bot);
        check_animation_calls(
            &rows,
            scenario,
            usize::from(reached_animator(&scene, bot, first))
                + usize::from(reached_animator(&scene, bot, again)),
            0,
        );
        check_animation_held(scenario, &scene, bot, &[(anim, host), (second, host)]);
    }

    // A nil host and a nil animation both reach the animator: 1523 passes both
    // through whatever they are and the door tests neither, and Ferroan's set
    // adds a nil id like any other — `AnimationSet::add` tests only the
    // already-plays case and its own bound.
    for (scenario, animation, named_host) in [
        ("anim-start-host-is-zero", anim, Uuid::nil()),
        ("anim-start-anim-id-is-zero", Uuid::nil(), host),
    ] {
        let (mut scene, owner, bot) = profile_scene();
        let ran = start_door(&mut scene, bot, animation, named_host, owner);
        check_gate_flags(&rows, scenario, &mut scene, bot);
        check_child_flag(&rows, scenario, &scene, bot);
        check_animation_calls(
            &rows,
            scenario,
            usize::from(reached_animator(&scene, bot, ran)),
            0,
        );
        check_animation_held(scenario, &scene, bot, &[(animation, named_host)]);
    }

    {
        let scenario = "anim-stop-owner";
        let (mut scene, owner, bot) = profile_scene();
        let first = start_door(&mut scene, bot, anim, host, owner);
        let stopped = stop_door(&mut scene, bot, anim, owner);
        check_gate_flags(&rows, scenario, &mut scene, bot);
        check_child_flag(&rows, scenario, &scene, bot);
        check_animation_calls(
            &rows,
            scenario,
            usize::from(reached_animator(&scene, bot, first)),
            usize::from(reached_animator(&scene, bot, stopped)),
        );
        // The set gave the animation up, so the double's log — which records
        // calls and not a set — is the only place the add still shows, and the
        // fixture's own `expected` arrays say the animator holds nothing.
        check_animation_held(scenario, &scene, bot, &[]);
    }

    // The stop does not test the set (1534): stopping an animation never started
    // still reaches `RemoveAnimation`, and Ferroan's set then gives up nothing,
    // which is the pin's own outcome at 125 — `remove` answers false while the
    // log carries the call.
    {
        let scenario = "anim-stop-without-start";
        let (mut scene, owner, bot) = profile_scene();
        let stopped = stop_door(&mut scene, bot, anim, owner);
        check_gate_flags(&rows, scenario, &mut scene, bot);
        check_child_flag(&rows, scenario, &scene, bot);
        check_animation_calls(
            &rows,
            scenario,
            0,
            usize::from(reached_animator(&scene, bot, stopped)),
        );
        check_animation_held(scenario, &scene, bot, &[]);
    }

    // --- animation: the refusals, per door ------------------------------------

    // `GetBotSP` answering null (1521–1522, 1532–1533): the gate admits and the
    // animator is never reached. Ferroan's door answers `true` — the door ran —
    // and the set stays empty, which is the same outcome read two ways.
    for (scenario, stop) in [
        ("anim-start-without-presence", false),
        ("anim-stop-without-presence", true),
    ] {
        let (mut scene, owner, bot) = profile_scene();
        drop_presence(&mut scene, bot);
        let ran = if stop {
            stop_door(&mut scene, bot, anim, owner)
        } else {
            start_door(&mut scene, bot, anim, host, owner)
        };
        assert!(ran, "{scenario}: the door ran over an absent presence");
        check_gate_flags(&rows, scenario, &mut scene, bot);
        check_child_flag(&rows, scenario, &scene, bot);
        check_animation_calls(&rows, scenario, 0, 0);
        check_animation_held(scenario, &scene, bot, &[]);
    }

    // The animator's own guard (83–84, 124–125). `anim-stop-child-presence`
    // starts while a root and then makes the presence a child, so the add landed
    // and the remove is the guard's: Ferroan's body carries the same guard in
    // both wrappers and the set keeps the animation.
    for (scenario, child_after_start) in [
        ("anim-start-child-presence", false),
        ("anim-stop-child-presence", true),
    ] {
        let (mut scene, owner, bot) = profile_scene();
        let mut added = 0usize;
        let mut held: Vec<(Uuid, Uuid)> = vec![];
        if child_after_start {
            let ran = start_door(&mut scene, bot, anim, host, owner);
            assert!(
                reached_animator(&scene, bot, ran),
                "{scenario}: the add reached the animator while a root"
            );
            added = 1;
            held.push((anim, host));
        }
        make_child(&mut scene, bot);
        let ran = if child_after_start {
            stop_door(&mut scene, bot, anim, owner)
        } else {
            start_door(&mut scene, bot, anim, host, owner)
        };
        assert!(ran, "{scenario}: the door ran over a child");
        check_gate_flags(&rows, scenario, &mut scene, bot);
        check_child_flag(&rows, scenario, &scene, bot);
        check_animation_calls(&rows, scenario, added, 0);
        check_animation_held(scenario, &scene, bot, &held);
    }

    // The gate's refusal, its two admissions and the two unknowns, each repeated
    // per door because each door runs its own gate (1518, 1529). A stranger is
    // refused and nothing reaches the animator; a nil caller is admitted and the
    // add lands; an unknown id and a removed bot are both refused at 279.
    for (scenario, stop, caller, kind) in [
        ("anim-start-stranger", false, stranger, Kind::Refused),
        ("anim-stop-stranger", true, stranger, Kind::Refused),
        ("anim-start-nil-caller", false, Uuid::nil(), Kind::Admitted),
        ("anim-start-unknown-bot", false, Uuid::nil(), Kind::Unknown),
        ("anim-start-after-remove", false, Uuid::nil(), Kind::Removed),
        ("anim-stop-unknown-bot", true, Uuid::nil(), Kind::Unknown),
        ("anim-stop-after-remove", true, Uuid::nil(), Kind::Removed),
    ] {
        let (mut scene, owner, bot) = profile_scene();
        let (asked, caller) = match kind {
            Kind::Unknown => (ghost, owner),
            Kind::Removed => {
                assert!(
                    remove_bot_door(&mut scene, bot, owner),
                    "{scenario}: the remove"
                );
                (bot, owner)
            }
            _ => (bot, caller),
        };
        let ran = if stop {
            stop_door(&mut scene, asked, anim, caller)
        } else {
            start_door(&mut scene, asked, anim, host, caller)
        };
        check_gate_flags(&rows, scenario, &mut scene, asked);
        check_child_flag(&rows, scenario, &scene, asked);
        // The admitted nil caller lands the add, so the count is read off the
        // scene and not written as a zero the other six kinds share.
        check_animation_calls(
            &rows,
            scenario,
            usize::from(reached_animator(&scene, asked, ran)),
            0,
        );
        match kind {
            Kind::Admitted => {
                assert!(ran, "{scenario}: the nil caller is admitted");
                check_animation_held(scenario, &scene, asked, &[(anim, host)]);
            }
            _ => {
                assert!(!ran, "{scenario}: the gate refuses");
                check_animation_held(scenario, &scene, asked, &[]);
            }
        }
    }

    // --- profile: the write ---------------------------------------------------

    for (scenario, about, email, written_image, url) in [
        (
            "profile-set-all-owner",
            Some("about the bot"),
            Some("probe@example.test"),
            Some(image),
            Some("https://example.test/probe"),
        ),
        (
            "profile-set-about-only",
            Some("about only"),
            None,
            None,
            None,
        ),
        ("profile-set-image-only", None, None, Some(image), None),
    ] {
        let (mut scene, owner, bot) = profile_scene();
        assert!(
            set_door(&mut scene, bot, about, email, written_image, url, owner),
            "{scenario}: the door ran"
        );
        let read = read_door(&mut scene, bot);
        check_gate_flags(&rows, scenario, &mut scene, bot);
        check_profile_calls(
            &rows,
            scenario,
            &mut scene,
            bot,
            &read,
            (
                about.unwrap_or(""),
                email.unwrap_or(""),
                written_image.unwrap_or_else(Uuid::nil),
                url.unwrap_or(""),
            ),
            false,
        );
    }

    // The gate's refusal and its two admissions on the write, and the two
    // unknowns. A refused write leaves every field as it was, so the read answers
    // the initials — which is also the read's own evidence that it has no gate,
    // and `profile-read-stranger-caller` below is the other half of the pair.
    for (scenario, caller, kind) in [
        ("profile-write-stranger", stranger, Kind::Refused),
        ("profile-write-nil-caller", Uuid::nil(), Kind::Admitted),
        ("profile-write-unknown-bot", Uuid::nil(), Kind::Unknown),
        ("profile-write-after-remove", Uuid::nil(), Kind::Removed),
    ] {
        let (mut scene, owner, bot) = profile_scene();
        let (asked, caller) = match kind {
            Kind::Unknown => (ghost, owner),
            Kind::Removed => {
                assert!(
                    remove_bot_door(&mut scene, bot, owner),
                    "{scenario}: the remove"
                );
                (bot, owner)
            }
            _ => (bot, caller),
        };
        // The admitted nil caller writes the ten-character text and the image the
        // fixture's block records; the refused stranger asks for a text, an
        // email, an image and a url it must not have; the two unknowns ask for a
        // text neither store can hold.
        let (about, email, written_image, url) = match kind {
            Kind::Admitted => (Some("nil caller"), None, Some(image), None),
            Kind::Refused => (
                Some("stranger"),
                Some("s@example.test"),
                Some(second),
                Some("u"),
            ),
            _ => (Some("ghost"), None, None, None),
        };
        let ran = set_door(&mut scene, asked, about, email, written_image, url, caller);
        match kind {
            Kind::Admitted => assert!(ran, "{scenario}: the nil caller is admitted"),
            _ => assert!(!ran, "{scenario}: the gate refuses"),
        }
        let read = read_door(&mut scene, asked);
        check_gate_flags(&rows, scenario, &mut scene, asked);
        check_profile_calls(
            &rows,
            scenario,
            &mut scene,
            asked,
            &read,
            (
                if ran { about.unwrap_or("") } else { "" },
                if ran { email.unwrap_or("") } else { "" },
                if ran {
                    written_image.unwrap_or_else(Uuid::nil)
                } else {
                    Uuid::nil()
                },
                if ran { url.unwrap_or("") } else { "" },
            ),
            false,
        );
    }

    // --- profile: the read ----------------------------------------------------

    {
        let scenario = "profile-read-never-set";
        let (mut scene, _owner, bot) = profile_scene();
        let read = read_door(&mut scene, bot);
        check_gate_flags(&rows, scenario, &mut scene, bot);
        check_profile_calls(
            &rows,
            scenario,
            &mut scene,
            bot,
            &read,
            ("", "", Uuid::nil(), ""),
            false,
        );
        assert!(
            matches!(read, crate::npc::BotProfileRead::Found(_)),
            "{scenario}: a record the session holds answers found"
        );
    }

    // **No gate runs on the read.** 1570 calls `GetBot` (267–274) and not
    // `GetBotWithPermission`, and the method takes no caller at all, so a caller
    // the write would refuse reads the profile it could not write. The fixture's
    // block is the owner's own write and a read with no caller in it, which is
    // the same claim: there is no caller to gate.
    {
        let scenario = "profile-read-stranger-caller";
        let (mut scene, owner, bot) = profile_scene();
        let about = "the owner wrote this";
        let email = "owner@example.test";
        let url = "https://example.test/owner";
        assert!(
            set_door(
                &mut scene,
                bot,
                Some(about),
                Some(email),
                Some(image),
                Some(url),
                owner
            ),
            "{scenario}: the write ran"
        );
        let read = read_door(&mut scene, bot);
        check_gate_flags(&rows, scenario, &mut scene, bot);
        check_profile_calls(
            &rows,
            scenario,
            &mut scene,
            bot,
            &read,
            (about, email, image, url),
            false,
        );
        assert!(
            matches!(read, crate::npc::BotProfileRead::Found(_)),
            "{scenario}: the read answers whatever the caller is"
        );
    }

    for (scenario, removed) in [
        ("profile-read-unknown-bot", false),
        ("profile-read-after-remove", true),
    ] {
        let (mut scene, owner, bot) = profile_scene();
        let asked = if removed {
            assert!(
                set_door(&mut scene, bot, Some("gone"), None, None, None, owner),
                "{scenario}: the write ran before the remove"
            );
            assert!(
                remove_bot_door(&mut scene, bot, owner),
                "{scenario}: the remove"
            );
            bot
        } else {
            ghost
        };
        let read = read_door(&mut scene, asked);
        check_gate_flags(&rows, scenario, &mut scene, asked);
        check_profile_calls(
            &rows,
            scenario,
            &mut scene,
            asked,
            &read,
            ("", "", Uuid::nil(), ""),
            false,
        );
        assert!(
            matches!(read, crate::npc::BotProfileRead::Unknown),
            "{scenario}: no record answers unknown"
        );
    }

    // --- profile: the cut the door does not apply -----------------------------

    // The two past-255 texts. The fixture records the door's pass-through whole,
    // because the cut is `NPCAvatar.profileAbout`'s setter (101–111) and
    // `NPCAvatar.cs` is not compiled here; Ferroan's cut is measured by
    // [`the_about_text_is_cut_to_the_first_255_code_units`], and the three lengths
    // this block records are the ones Ferroan's record must still hold uncapped
    // (1547 writes the record whole).
    for (scenario, about) in [
        ("profile-about-past-255-is-passed-whole", "a".repeat(300)),
        ("profile-about-non-ascii-past-255", "café ✓ — ü".repeat(60)),
    ] {
        let (mut scene, owner, bot) = profile_scene();
        assert!(
            set_door(&mut scene, bot, Some(&about), None, None, None, owner),
            "{scenario}: the door ran"
        );
        let read = read_door(&mut scene, bot);
        check_gate_flags(&rows, scenario, &mut scene, bot);
        check_profile_calls(
            &rows,
            scenario,
            &mut scene,
            bot,
            &read,
            (&about, "", Uuid::nil(), ""),
            true,
        );
        assert_eq!(
            fixture_number(&rows, scenario, "about_characters"),
            i64::try_from(about.chars().count()).expect("the count fits"),
            "{scenario}: about_characters"
        );
        if scenario.ends_with("non-ascii-past-255") {
            assert_eq!(
                fixture_number(&rows, scenario, "about_utf8_bytes"),
                i64::try_from(about.len()).expect("the count fits"),
                "{scenario}: about_utf8_bytes"
            );
            assert!(
                about.len() > about.chars().count(),
                "{scenario}: the text is multibyte, so the cut's unit and the \
                 bound's are not the same"
            );
        }
    }

    // --- the two stores against each other ------------------------------------

    // The LSL profile setters write only the NPC's fields, so the NPC's about
    // text wins over the record's at 1584 while the record still holds what
    // `SetBotProfile` wrote (1547), and the two disagree.
    {
        let scenario = "profile-read-lets-the-npc-about-win";
        let (mut scene, owner, bot) = profile_scene();
        let record_about = "from the record";
        let npc_about = "from the npc";
        assert!(
            set_door(&mut scene, bot, Some(record_about), None, None, None, owner),
            "{scenario}: the write ran"
        );
        scene.npcs.get_mut(&bot).unwrap().profile_about = npc_about.to_owned();
        let read = read_door(&mut scene, bot);
        check_gate_flags(&rows, scenario, &mut scene, bot);
        check_profile_calls(
            &rows,
            scenario,
            &mut scene,
            bot,
            &read,
            (record_about, "", Uuid::nil(), ""),
            false,
        );
        check_extra_flag(&rows, scenario, "npc_about_is_the_script_value", true);
        check_extra_flag(&rows, scenario, "profile_about_is_the_npc_value", true);
        let crate::npc::BotProfileRead::Found(profile) = &read else {
            unreachable!("asserted above")
        };
        assert_eq!(profile.about_text, npc_about, "{scenario}: the NPC wins");
    }

    // The overwrite is unconditional (1584–1585): an NPC holding an empty about
    // text and a zero image id answers empty and zero even where the record
    // holds a text and an id, and the two stores then disagree on both.
    {
        let scenario = "profile-read-lets-an-empty-npc-win";
        let (mut scene, owner, bot) = profile_scene();
        let record_about = "from the record";
        assert!(
            set_door(
                &mut scene,
                bot,
                Some(record_about),
                None,
                Some(image),
                None,
                owner
            ),
            "{scenario}: the write ran"
        );
        {
            let npc = scene.npcs.get_mut(&bot).unwrap();
            npc.profile_about.clear();
            npc.profile_image = Uuid::nil();
        }
        let read = read_door(&mut scene, bot);
        check_gate_flags(&rows, scenario, &mut scene, bot);
        check_profile_calls(
            &rows,
            scenario,
            &mut scene,
            bot,
            &read,
            (record_about, "", image, ""),
            false,
        );
        check_extra_flag(
            &rows,
            scenario,
            "profile_about_is_empty_over_a_record",
            true,
        );
        check_extra_flag(&rows, scenario, "profile_image_is_zero_over_a_record", true);
        let crate::npc::BotProfileRead::Found(profile) = &read else {
            unreachable!("asserted above")
        };
        assert!(
            profile.about_text.is_empty(),
            "{scenario}: the empty NPC wins"
        );
        assert!(profile.image_id.is_nil(), "{scenario}: the zero NPC wins");
    }

    // --- all four over one bot ------------------------------------------------

    {
        let scenario = "all-four-over-one-bot";
        let (mut scene, owner, bot) = profile_scene();
        let about = "all four";
        let email = "all@example.test";
        let url = "https://example.test/all";
        let first = start_door(&mut scene, bot, anim, host, owner);
        let stopped = stop_door(&mut scene, bot, anim, owner);
        assert!(
            set_door(
                &mut scene,
                bot,
                Some(about),
                Some(email),
                Some(image),
                Some(url),
                owner
            ),
            "{scenario}: the write ran"
        );
        let read = read_door(&mut scene, bot);
        check_gate_flags(&rows, scenario, &mut scene, bot);
        check_child_flag(&rows, scenario, &scene, bot);
        check_animation_calls(
            &rows,
            scenario,
            usize::from(reached_animator(&scene, bot, first)),
            usize::from(reached_animator(&scene, bot, stopped)),
        );
        check_animation_held(scenario, &scene, bot, &[]);
        check_profile_calls(
            &rows,
            scenario,
            &mut scene,
            bot,
            &read,
            (about, email, image, url),
            false,
        );
    }
}

// ── what the fixture cannot record ────────────────────────────────────────────

/// Q637: the give raises the transfer the avatar would raise, with the five
/// arguments `NPCAvatar.GiveMoney` (`NPCAvatar.cs` 163–166) passes at 165, and
/// nothing else happens.
///
/// **There is no recording of this one.** `IBotManager.cs` declares no give
/// door, nothing in the pin calls `GiveMoney`, and `NPCAvatar.cs` is not
/// compiled into the oracle, so `fixtures/npc/bot-anim-profile.txt` has no block
/// for it. The gate is Ferroan's addition and not the pin's — the pin's bot
/// doors are the region's permission surface and this door has no twin there —
/// and [`crate::npc::BotGiveVerdict::Gate`] names it as a divergence.
///
/// The delivery is left open as Q38b's (P1.15a–h) and this row builds no money
/// module, so the verdict is the whole of the door's answer: the transfer as a
/// value, and no post, no alert and no module call beside it. The pin's own
/// chain ends the same way with the module it ships, because
/// `SampleMoneyModule.MoneyTransferAction` (736–739) has an empty body, and
/// [`crate::money::MoneyModule::do_money_transfer`] is **not** this path: the
/// pin's give reaches the event chain at `Scene.cs` 3714 into
/// `Scene.PacketHandlers.cs` 292–299 into `EventManager.cs` 1468.
#[test]
fn the_bot_give_raises_the_transfer_the_avatar_would_raise() {
    let (mut scene, owner, bot) = profile_scene();
    let target = Uuid::from_u128(Q637_IMAGE);

    let verdict = give_door(&mut scene, bot, target, 250, owner);
    let crate::npc::BotGiveVerdict::Raised(transfer) = &verdict else {
        panic!("the owner's give raised a transfer, answered {verdict:?}");
    };
    // 165: `OnMoneyTransferRequest(m_uuid, target, amount, 1, "Payment")`.
    assert_eq!(transfer.source, bot, "the source is the avatar's own id");
    assert_eq!(
        transfer.destination, target,
        "the target is raised as given"
    );
    assert_eq!(transfer.amount, 250, "the amount is raised as given");
    assert_eq!(
        transfer.transaction_type,
        crate::npc::BOT_GIVE_TRANSACTION_TYPE,
        "165 passes the fixed 1"
    );
    assert_eq!(
        transfer.transaction_type, 1,
        "and it is 1 and not the 2 the object-give twin passes at \
         SampleMoneyModule.cs 217"
    );
    assert_eq!(
        transfer.description,
        crate::npc::BOT_GIVE_DESCRIPTION,
        "165 passes the fixed description"
    );
    assert_eq!(
        transfer.description, "Payment",
        "and the description is that one"
    );

    // The gate, as every other bot door runs it: a stranger is refused and the
    // nil caller is admitted, over `CheckPermissions`'s private half
    // (`BotManager.cs` 482–486).
    assert_eq!(
        give_door(&mut scene, bot, target, 250, stranger_id()),
        crate::npc::BotGiveVerdict::Gate,
        "a stranger is refused"
    );
    assert!(
        matches!(
            give_door(&mut scene, bot, target, 250, Uuid::nil()),
            crate::npc::BotGiveVerdict::Raised(_)
        ),
        "the nil caller is admitted"
    );
    assert!(
        matches!(
            give_door(&mut scene, bot, target, 250, bot),
            crate::npc::BotGiveVerdict::Raised(_)
        ),
        "the bot ordering itself is admitted (458–459)"
    );
    assert_eq!(
        give_door(&mut scene, ghost_id(), target, 250, owner),
        crate::npc::BotGiveVerdict::Gate,
        "an id the session never held is refused at 279"
    );

    // The pin tests nothing about the target: not the region, not the target's
    // presence, and not that it is not the source. All three reach the raise.
    for target in [Uuid::nil(), ghost_id(), bot] {
        let crate::npc::BotGiveVerdict::Raised(transfer) =
            give_door(&mut scene, bot, target, 1, owner)
        else {
            panic!("the give raised for {target}");
        };
        assert_eq!(
            transfer.destination, target,
            "the target is raised as given"
        );
    }

    // A negative amount is one a money module would refuse, and the door raises
    // the same: 165 narrows nothing and tests nothing, and the amount is an
    // `int` at both ends.
    let crate::npc::BotGiveVerdict::Raised(transfer) =
        give_door(&mut scene, bot, target, i32::MIN, owner)
    else {
        panic!("the give raised for a negative amount");
    };
    assert_eq!(transfer.amount, i32::MIN, "the amount is not bounded here");

    // The remove takes the record and the gate with it, so a give out of a bot
    // the session no longer holds is refused as the pin's `GetBot` refuses it.
    assert!(remove_bot_door(&mut scene, bot, owner), "the remove ran");
    assert_eq!(
        give_door(&mut scene, bot, target, 250, owner),
        crate::npc::BotGiveVerdict::Gate,
        "a removed bot raises nothing"
    );
}

/// Q637: which sequence number a pack carries is a property of the presence and
/// not of the door that reached the animator. A bot's is 1 whatever the set
/// already holds and however the add was asked for, and nothing is spent from
/// the counter a real avatar's climbs from.
///
/// `NPCAvatar.NextAnimationSequenceNumber` (`NPCAvatar.cs` 654–658) is a getter
/// returning the literal 1 and a setter doing nothing, and the pin reads that
/// one expression at both of its sequence sites — `AddAnimation` (92) and
/// `TrySetMovementAnimation` (231) at Pin10 — over the presence's own
/// controlling client. `BotManager.StartBotAnimation` (1515–1524) and an LSL
/// `llStartAnimation` both reach that one `AddAnimation`, so both of Ferroan's
/// doors and the script path alike carry 1 on a bot's presence and spend nothing
/// (`Animator::next_sequence`; Q476 owns the counter). The fixture records the
/// two ids and not this one, because the number is the avatar's and the avatar
/// is not compiled.
#[test]
fn a_bot_s_animation_carries_the_sequence_number_a_bot_client_answers() {
    let (mut scene, owner, bot) = profile_scene();
    let first = Uuid::from_u128(Q637_ANIM);
    let second = Uuid::from_u128(Q637_ANIM_TWO);
    let host = Uuid::from_u128(Q637_HOST);
    let third = Uuid::from_u128(Q637_THIRD);

    assert!(start_door(&mut scene, bot, first, host, owner));
    assert!(start_door(&mut scene, bot, second, host, owner));
    let held = bot_animations(&scene, bot);
    assert_eq!(held.len(), 2, "both adds landed");
    for anim in &held {
        assert_eq!(anim.sequence, 1, "every animation a bot adds carries 1");
    }
    assert_eq!(held[0].animation, first, "in the order they were added");
    assert_eq!(held[1].animation, second, "in the order they were added");
    assert_eq!(held[0].object_id, host, "the host rides the add");
    assert_eq!(held[1].object_id, host, "the host rides the add");

    // The number is the presence's and not the door's, so the same add asked
    // for through the script wrapper on this bot's presence carries 1 too:
    // `BotManager.StartBotAnimation` and an LSL `llStartAnimation` both reach
    // the pin's one `AddAnimation` (92), which reads the same expression, and
    // the sequence number a door spends is not the door's to spend.
    scene
        .presences
        .get_mut(&bot)
        .expect("the bot's presence")
        .body
        .add_scripted_animation(third, Uuid::nil());
    let held = bot_animations(&scene, bot);
    assert_eq!(held.len(), 3, "the script add landed too");
    for (index, anim) in held.iter().enumerate() {
        assert_eq!(
            anim.sequence, 1,
            "add {index} carries the number a bot's client answers, however it was asked for"
        );
    }

    // The other half, without which the three assertions above would also pass
    // on an animator that answered 1 to everybody. It is the same wrapper twice
    // on the owner, whose presence's controlling client is an `LLClientView`
    // and spends `NextAnimationSequenceNumber`'s counter (`LLClientView.cs`
    // 455–460 at Pin10): `Interlocked.Increment` over a start the clock masks,
    // so the first add carries 1 whenever that mask reads zero and the value
    // itself witnesses nothing. The step does. Two successive adds carry
    // numbers one apart, and an animator answering a constant to everybody
    // advances nothing, so this is the half that tells the two presences
    // apart at any instant of the clock.
    let fourth = Uuid::from_u128(Q637_ANIM_FOUR);
    for animation in [third, fourth] {
        scene
            .presences
            .get_mut(&owner)
            .expect("the owner's presence")
            .body
            .add_scripted_animation(animation, Uuid::nil());
    }
    let owner_held = scene
        .presences
        .get(&owner)
        .expect("the owner's presence")
        .body
        .animator()
        .animations()
        .others()
        .to_vec();
    assert_eq!(owner_held.len(), 2, "both viewer adds landed");
    assert_eq!(
        owner_held[0].animation, third,
        "in the order they were added"
    );
    assert_eq!(
        owner_held[1].animation, fourth,
        "in the order they were added"
    );
    assert_eq!(
        owner_held[1].sequence,
        owner_held[0].sequence.wrapping_add(1),
        "two successive viewer adds advance the clock-masked counter by one, \
         the step a constant never takes"
    );
}

/// Q637: the whole packet an observer is sent for a seated bot, which is where
/// the two sequence numbers meet and the only place both can be read at once.
///
/// The pack is `Animator.GetArrays` — the default first unless it is nil, then
/// the others — and it is the wire and not the set: a port that reads the
/// presence's client at the add and not at the movement default leaves
/// [`check_animation_held`] green and the viewer wrong: the pack then carries a
/// clock-masked number beside the add's 1 where Pin10 requires 1 twice, because
/// `TrySetMovementAnimation` (231) and `AddAnimation` (92) read the one
/// expression `m_scenePresence.ControllingClient.NextAnimationSequenceNumber`
/// and an `IsNPC` presence's controlling client is the `NPCAvatar` (654–658),
/// which answers 1 and spends nothing.
///
/// The sit is `BotManager.SitBotOnObject` (1470–1477) over Q629's sit body, the
/// add is `BotManager.StartBotAnimation` (1515–1524), and the observer is the
/// owner [`profile_scene`] seated: an NPC has no circuit of its own, so the
/// packet is read off the viewer the pin's `SendAnimPack` sends it to. The
/// default read back is the sit's and not the `STAND` a new set holds, which is
/// what makes the movement site the one under test — a port that never moved
/// the set would carry `STAND` at its own literal 1 and pass a packet check
/// that did not name it.
#[test]
fn a_seated_bot_s_observer_packet_carries_the_bot_s_one_sequence_number() {
    let (mut scene, owner, bot) = profile_scene();
    let seat = sit_part(
        &mut scene,
        Q637_SEAT,
        2,
        [128.0, 128.0, 25.0],
        &Seat::new([0.0, 0.0, 1.0], [0.0, 0.0, 0.0, 1.0], 4.0),
    );
    assert!(sit_bot_door(&mut scene, bot, seat, owner), "the sit ran");
    assert!(
        scene
            .presences
            .get(&bot)
            .expect("the bot's presence")
            .body
            .sitting_on()
            .is_some(),
        "the seat was taken, so the sit's movement animation is the default"
    );
    let added = Uuid::from_u128(Q637_ANIM);
    let host = Uuid::from_u128(Q637_HOST);
    assert!(start_door(&mut scene, bot, added, host, owner));

    // The pack is owed by both doors and sent by the frame's own tick, which
    // `answer` does not run, so the test sends it here and reads what the
    // observer was sent rather than what the set holds.
    let feed = scene
        .viewers
        .get(&owner)
        .expect("the owner's viewer")
        .link
        .feed
        .clone();
    feed.take_avatar_packets(usize::MAX);
    scene.send_animation_packs();
    let packs: Vec<Vec<crate::animation::Anim>> = feed
        .take_avatar_packets(usize::MAX)
        .into_iter()
        .filter_map(|packet| match packet {
            AvatarPacket::Animations { agent, animations } if agent == bot => Some(animations),
            _ => None,
        })
        .collect();
    assert_eq!(
        packs.len(),
        1,
        "one animation pack for the bot, the sit's and the add's together"
    );
    let animations = &packs[0];
    assert_eq!(
        animations.len(),
        2,
        "the default and the add, `GetArrays` default first"
    );
    assert_eq!(
        animations[0].animation,
        crate::animation::default_animation("SIT").expect("the table holds SIT"),
        "the sit set the default, so the movement site is the one under test"
    );
    assert_eq!(
        animations[0].sequence, 1,
        "the movement default takes its number from the presence's client (231)"
    );
    assert_eq!(animations[1].animation, added, "the add (1523)");
    assert_eq!(animations[1].object_id, host, "the add's host (1523)");
    assert_eq!(
        animations[1].sequence, 1,
        "the add takes its number from the same client (92)"
    );
    assert_eq!(
        animations[0].sequence, animations[1].sequence,
        "both sites read one expression off one presence"
    );
}

/// Q637: the stop passes the pin's literal `false` (`BotManager.cs` 1534), and
/// the flag's effect is the one thing a wrong port changes without changing any
/// id. `AnimationSet::remove` with `false` resets the default to `STAND` when
/// the stop names it and with `true` leaves no default at all — nil, sequence 1
/// (`Animation/AnimationSet.cs`, cited at `frame/scene_bot_give_anim_profile.rs`).
///
/// The fixture records the flag the door passed and not what the set did with
/// it, because `ScenePresenceAnimator.cs` is not compiled here; this is the
/// other half, and it is not vacuous: a port passing `true` leaves the default
/// nil and the last assertion below fails.
#[test]
fn a_bot_stop_resets_the_default_rather_than_leaving_none() {
    let (mut scene, owner, bot) = profile_scene();
    let standing = crate::animation::STAND;
    let other = Uuid::from_u128(Q637_ANIM);

    // A new set's default is `STAND` sequence 1 with nothing beside it, and a
    // bot's start of the default is refused by the set's own already-plays test —
    // the pin's `Add` answers false at 90 and sends no pack.
    assert_eq!(
        bot_default(&scene, bot),
        Some(standing_anim()),
        "the default a new set holds"
    );
    assert!(start_door(&mut scene, bot, standing, Uuid::nil(), owner));
    assert!(
        bot_animations(&scene, bot).is_empty(),
        "the default is not an other, so the start gave up nothing"
    );
    assert_eq!(
        bot_default(&scene, bot),
        Some(standing_anim()),
        "and the refused start left the default alone"
    );

    // An other animation is given up and the default is untouched either way.
    assert!(start_door(&mut scene, bot, other, Uuid::nil(), owner));
    assert_eq!(
        bot_animations(&scene, bot),
        vec![crate::animation::Anim {
            animation: other,
            sequence: 1,
            object_id: Uuid::nil(),
        }],
        "the other landed with the sequence a bot's client answers"
    );
    assert!(stop_door(&mut scene, bot, other, owner));
    assert!(
        bot_animations(&scene, bot).is_empty(),
        "the stop gave it up"
    );
    assert_eq!(
        bot_default(&scene, bot),
        Some(standing_anim()),
        "and left the default alone"
    );

    // Stopping the default with the pin's `false` resets it, which for a set
    // already on `STAND` changes nothing and leaves the default in place. With
    // `true` it would be nil, sequence 1, and the viewer would be sent no
    // default at all.
    assert!(stop_door(&mut scene, bot, standing, owner));
    assert_eq!(
        bot_default(&scene, bot),
        Some(standing_anim()),
        "the stop with the pin's flag leaves the default at STAND and not nil"
    );
}

/// Q637: the about text is cut to the first 255 **code units** on the way to the
/// module's record, and the record beside it keeps the whole text.
///
/// `NPCAvatar.profileAbout`'s setter (`NPCAvatar.cs` 101–111) is
/// `if (value.Length > 255) m_profileAbout = value.Substring(0, 255); else
/// m_profileAbout = value;` — `Length` and `Substring` both count UTF-16 code
/// units — and `BotManager.SetBotProfile` writes the record's field whole at
/// 1547 and the NPC's through that setter at 1559. So the two differ for a text
/// past 255 code units, only the record's survives the NPC's removal, and
/// `GetBotProfile` answers the NPC's while the module holds one (1584).
///
/// The setter is not compiled into the oracle, so the fixture records the
/// door's pass-through whole and this test measures Ferroan's cut against
/// 101–111. The cut runs on a character border and not on a code-unit one, which
/// is the one divergence and the reason it is a function and not a `truncate`;
/// the last case below is it.
#[test]
fn the_about_text_is_cut_to_the_first_255_code_units() {
    let (mut scene, owner, bot) = profile_scene();

    // Exactly 255 code units: no cut, and the two stores agree.
    let exact = "a".repeat(crate::npc::PROFILE_ABOUT_CHARACTERS);
    assert!(set_door(
        &mut scene,
        bot,
        Some(&exact),
        None,
        None,
        None,
        owner
    ));
    assert_eq!(
        scene.npcs.get(&bot).unwrap().profile_about,
        exact,
        "255 code units is not past the setter's test"
    );
    assert_eq!(
        bot_state(&mut scene, bot).unwrap().about_text,
        exact,
        "and the record holds the same"
    );

    // 256: the setter cuts one code unit and the record keeps 256.
    let over = "a".repeat(crate::npc::PROFILE_ABOUT_CHARACTERS + 1);
    assert!(set_door(
        &mut scene,
        bot,
        Some(&over),
        None,
        None,
        None,
        owner
    ));
    assert_eq!(
        scene.npcs.get(&bot).unwrap().profile_about.len(),
        crate::npc::PROFILE_ABOUT_CHARACTERS,
        "the NPC's copy is cut to 255 bytes of ASCII"
    );
    assert_eq!(
        bot_state(&mut scene, bot).unwrap().about_text.len(),
        over.len(),
        "the record's copy is not cut (1547)"
    );

    // The cut counts code units and not bytes, so a two-byte text is cut to 255
    // of them, which is 510 bytes and not 255.
    let wide = "é".repeat(300);
    assert!(set_door(
        &mut scene,
        bot,
        Some(&wide),
        None,
        None,
        None,
        owner
    ));
    let cut = scene.npcs.get(&bot).unwrap().profile_about.clone();
    assert_eq!(
        cut.chars().count(),
        crate::npc::PROFILE_ABOUT_CHARACTERS,
        "255 code units, counted in characters for a BMP text"
    );
    assert_eq!(
        cut.len(),
        2 * crate::npc::PROFILE_ABOUT_CHARACTERS,
        "and 510 bytes"
    );
    assert_eq!(
        bot_state(&mut scene, bot).unwrap().about_text.len(),
        wide.len(),
        "the record keeps all 600 bytes"
    );

    // A text whose 255th code unit would be the first half of an astral pair is
    // cut before the pair and not inside it: 254 BMP characters and then one
    // above U+FFFF, which is two code units, leaves 254 characters and no lone
    // surrogate. The pin's `Substring(0, 255)` keeps one here, which .NET permits
    // and no encoder renders — the divergence [`crate::npc::cap_profile_about`]
    // names.
    let mixed = format!(
        "{}{}",
        "a".repeat(crate::npc::PROFILE_ABOUT_CHARACTERS - 1),
        "\u{1F600}"
    );
    assert!(set_door(
        &mut scene,
        bot,
        Some(&mixed),
        None,
        None,
        None,
        owner
    ));
    let cut = scene.npcs.get(&bot).unwrap().profile_about.clone();
    assert_eq!(
        cut.chars().count(),
        crate::npc::PROFILE_ABOUT_CHARACTERS - 1,
        "the astral character's first code unit is the 255th, so the cut stops \
         before it"
    );
    assert_eq!(
        cut.len(),
        crate::npc::PROFILE_ABOUT_CHARACTERS - 1,
        "in bytes"
    );
    assert!(
        !cut.contains('\u{1F600}'),
        "and no half of the pair is left in a string no encoder renders"
    );
    assert_eq!(
        bot_state(&mut scene, bot).unwrap().about_text,
        mixed,
        "the record keeps the whole text the pin's setter would have cut"
    );
}

/// Q637: the three text fields are bounded on the caller's thread before any of
/// them is copied, under `region.bot-profile-bytes`, and a field past the bound
/// refuses the whole door with a readout naming the limit.
///
/// The pin reads no cap at all — `SetBotProfile` (1541–1563) hands all three
/// texts to the record and to the module whole — so this is a divergence and
/// `docs/limits/region.bot-profile-bytes.md` names it. The bound is charged once
/// per field and not short-circuiting, so a text past the bound in three fields
/// reports three times and an operator sees all three.
///
/// The counter is process-global and monotonic, so this takes
/// [`crate::parcels::limits_lock`] as Q636's bound test does and compares a
/// **delta** and not an absolute: libtest does not order the tests in a binary,
/// and another test charging this id between a capture and an assertion would
/// move it.
#[test]
fn the_profile_fields_are_bounded_and_the_readout_names_the_limit() {
    let _limits = crate::parcels::limits_lock();
    let refusals = |id: &str| -> u64 {
        let prefix = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"refuse\"}} ");
        for line in ferroan_diag::metrics().lines() {
            if let Some(rest) = line.strip_prefix(&prefix) {
                return rest.parse().expect("the counter is a number");
            }
        }
        0
    };
    let id = ferroan_diag::BOT_PROFILE_BYTES;
    let before = refusals(id);

    let frame = TerrainFrame::start_without_map().unwrap();
    let owner = Uuid::from_u128(Q637_OWNER);
    let bot = frame
        .create_bot(bot_input(owner, Uuid::nil(), "", true))
        .unwrap()
        .blocking_wait()
        .unwrap()
        .expect("the bot");

    // At the bound, and not a byte under it: the test is `len > bound`, so the
    // bound itself is admitted and one byte more is not.
    let at_bound = "a".repeat(crate::npc::BOT_PROFILE_BYTES);
    assert!(
        frame
            .set_bot_profile(bot, Some(&at_bound), None, None, None, owner)
            .unwrap()
            .blocking_wait()
            .unwrap(),
        "a field of {} bytes is admitted",
        at_bound.len()
    );
    assert_eq!(
        refusals(id),
        before,
        "the admitted field charged nothing, and the bound is not below the \
         pin's own 765-byte cut"
    );

    // Past it, in one field: refused, with one readout.
    let over = "a".repeat(crate::npc::BOT_PROFILE_BYTES + 1);
    assert!(
        !frame
            .set_bot_profile(bot, Some(&over), None, None, None, owner)
            .unwrap()
            .blocking_wait()
            .unwrap(),
        "a field of {} bytes is refused",
        over.len()
    );
    assert_eq!(
        refusals(id) - before,
        1,
        "one refusal for the one field past the bound"
    );

    // The bound is charged in bytes, the unit the limit counts, and a multibyte
    // field past it is refused for its bytes and not its characters.
    let before = refusals(id);
    assert!(
        !frame
            .set_bot_profile(
                bot,
                None,
                Some(&"é".repeat(crate::npc::BOT_PROFILE_BYTES / 2 + 1)),
                None,
                None,
                owner
            )
            .unwrap()
            .blocking_wait()
            .unwrap(),
        "a multibyte field is charged in bytes"
    );
    assert_eq!(refusals(id) - before, 1, "one refusal for the email field");

    // Three fields past the bound report three times, because the door walks the
    // three with `&=` and not with `all`.
    let before = refusals(id);
    assert!(
        !frame
            .set_bot_profile(bot, Some(&over), Some(&over), None, Some(&over), owner)
            .unwrap()
            .blocking_wait()
            .unwrap(),
        "the whole door is refused"
    );
    assert_eq!(
        refusals(id) - before,
        3,
        "every past-bound field reports, so an operator sees all three"
    );

    // A refusal leaves every field as it was, and it precedes the gate, so a
    // stranger asking for an over-long field is refused on the bound and not on
    // the permission.
    let crate::npc::BotProfileRead::Found(profile) =
        frame.get_bot_profile(bot).unwrap().blocking_wait().unwrap()
    else {
        panic!("the bot holds a record");
    };
    assert_eq!(
        profile.about_text.len(),
        crate::npc::PROFILE_ABOUT_CHARACTERS,
        "the admitted 1024-byte text reached the record whole and the read \
         answers the NPC's cut copy over it (1584)"
    );
    assert!(
        profile.email.is_empty(),
        "and the refused ones were not written"
    );
    assert!(
        profile.profile_url.is_empty(),
        "and the refused ones were not written"
    );
    let before = refusals(id);
    assert!(
        !frame
            .set_bot_profile(bot, Some(&over), None, None, None, stranger_id())
            .unwrap()
            .blocking_wait()
            .unwrap(),
        "a stranger is refused too"
    );
    assert_eq!(
        refusals(id) - before,
        1,
        "the bound is charged before the gate is read"
    );
}

/// Q637: the read has no gate and the write has one, and the read answers the
/// NPC's two fields over the record's while the module holds an NPC for the id.
///
/// `GetBotProfile` (1565–1588) reads `GetBot` (267–274) and takes no caller, so
/// any caller in the region reads any bot's profile, while `SetBotProfile`
/// (1541–1563) gates at 1544–1545 through `GetBotWithPermission` (276–282). The
/// fixture records both halves; this is Ferroan's side of the pair
/// `profile-write-stranger` and `profile-read-stranger-caller` name, and the
/// second half of it: the two stores the read reconciles, and which of the four
/// fields each one can write.
#[test]
fn the_profile_read_has_no_gate_and_the_write_has_one() {
    let (mut scene, owner, bot) = profile_scene();
    let stranger = stranger_id();
    let written_image = Uuid::from_u128(Q637_IMAGE);

    assert!(
        !set_door(&mut scene, bot, Some("written"), None, None, None, stranger),
        "the write gates at 1544–1545"
    );
    assert!(
        matches!(
            read_door(&mut scene, bot),
            crate::npc::BotProfileRead::Found(_)
        ),
        "the read has no gate at all (1570)"
    );

    // The NPC's two win over the record's, unconditionally (1584–1585), and the
    // record's two are the only writers of the email and the url, because
    // `INPC` carries no field for either.
    assert!(set_door(
        &mut scene,
        bot,
        Some("from the record"),
        Some("record@example.test"),
        Some(written_image),
        Some("https://example.test/record"),
        owner
    ));
    {
        let npc = scene.npcs.get_mut(&bot).unwrap();
        npc.profile_about = "from the npc".to_owned();
        npc.profile_image = Uuid::from_u128(Q637_ANIM_TWO);
    }
    let crate::npc::BotProfileRead::Found(profile) = read_door(&mut scene, bot) else {
        panic!("the session holds the record");
    };
    assert_eq!(profile.about_text, "from the npc", "1584 overwrites");
    assert_eq!(
        profile.image_id,
        Uuid::from_u128(Q637_ANIM_TWO),
        "1585 overwrites"
    );
    assert_eq!(
        profile.email, "record@example.test",
        "INPC carries no email field, so 1547 is its only writer"
    );
    assert_eq!(
        profile.profile_url, "https://example.test/record",
        "and neither does it carry a profile url, so 1550 is"
    );
    assert_eq!(
        bot_state(&mut scene, bot).unwrap().about_text,
        "from the record",
        "and the record keeps what 1547 wrote"
    );

    // A null argument leaves its field as it was (1547–1550's tests), so a write
    // of one field does not clear the other three.
    assert!(set_door(
        &mut scene,
        bot,
        None,
        Some("new@example.test"),
        None,
        None,
        owner
    ));
    let crate::npc::BotProfileRead::Found(profile) = read_door(&mut scene, bot) else {
        panic!("the session holds the record");
    };
    assert_eq!(
        profile.about_text, "from the npc",
        "the about text survived"
    );
    assert_eq!(
        profile.image_id,
        Uuid::from_u128(Q637_ANIM_TWO),
        "and so did the image id"
    );
    assert_eq!(
        profile.profile_url, "https://example.test/record",
        "and the url"
    );
    assert_eq!(
        profile.email, "new@example.test",
        "and the email is the one written"
    );
    assert_eq!(
        bot_state(&mut scene, bot).unwrap().image_id,
        written_image,
        "while the record's own image id is the one 1549 wrote"
    );
}
