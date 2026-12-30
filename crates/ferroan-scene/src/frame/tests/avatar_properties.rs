// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q885's (P5.47d) NPC arm against the recording's own birth rows: the three
//! fields `UserProfileModule.RequestAvatarProperties`'s NPC arm reads off a root
//! bot (`UserProfileModule.cs` 1647-1655, behind `FindPresence` 1957-1964), and
//! the one of the three that no other test in the workspace can pin.
//!
//! The route test in `crates/ferroan-region/src/main.rs` compares both replies
//! against `fixtures/profiles/botprofile.json` on every side of the birth field
//! except the field itself, and the reason is circularity rather than care: the
//! expected bytes it compares against are cut from `frame.avatar_properties(bot)`
//! — the same production lookup under test — so a lookup that answers the wrong
//! text for every bot moves the expectation with it and the test stays green.
//! The formatter is pinned separately, by
//! `the_birth_text_is_the_en_us_general_form_of_the_instant` in
//! `crates/ferroan-scene/src/npc.rs` against all six recorded instants, and the
//! sender's cut by `the_text_widths_this_route_uses_are_the_recorded_ones` in
//! `crates/ferroan-client/src/circuit_avatar_properties.rs`. Neither reaches the
//! line that joins them: `frame/scene_avatar_properties.rs`'s `born:` field,
//! which reads the record's instant and formats it.
//!
//! So this module gives the bot a recorded instant and requires the lookup to
//! answer the recording's own text for it, with the expectation read out of the
//! fixture and never out of Ferroan. The pin stores the formatted string at
//! create (`NPCModule.cs` 179, 232) and reads it back at 1650; Ferroan stores the
//! instant and formats it on the way out, which is the same text by
//! `born_text`'s own pin and is worth a test of its own for that reason alone.

use super::*;

/// The bot this module seats, distinct from every other test's ids.
const Q885_BOT: u128 = 0x885_0001;

/// The avatar-properties recording at `fixtures/profiles/botprofile.json`, read
/// as JSON. The client's and the region's copies of this shape are `#[cfg(test)]`
/// modules beside the code they test and neither crate can reach this one, so
/// the three read the one file with their own eyes.
fn botprofile() -> serde_json::Value {
    serde_json::from_str(include_str!(
        "../../../../../fixtures/profiles/botprofile.json"
    ))
    .expect("fixtures/profiles/botprofile.json parses")
}

/// The lookup answers the recording's birth text for the bot's own recorded
/// instant, for all six of them.
///
/// The expectation is the fixture's `born` row text — what the pinned
/// `DateTime.UtcNow.ToString()` answered under the culture the region installs
/// (`ProcessSetupService.cs` 31-35), captured by `tools/profiles-oracle
/// botprofile` — and the instant is the same row's `unix_ms`, written onto the
/// record the way `NPCModule.cs` 179 and 232 would have written the string it
/// stores. Nothing here reads the text back out of Ferroan, so a lookup that
/// answered the epoch, or another bot's instant, or a field of its own, reddens
/// on the row it moved.
///
/// The two presence tests in front of the arm are read off the scene as well, so
/// that a silence would be read as the arm's and not as a bot that was never
/// seated: `FindPresence`'s `GetScenePresence` and `!IsChildAgent` (1959-1960)
/// and the arm's own `p.IsNPC` (1648).
#[test]
fn the_profile_lookup_returns_the_recorded_birth_text_of_the_bots_own_instant() {
    let recording = botprofile();
    assert_eq!(
        recording["pin"]
            .as_str()
            .expect("the recording names its pin"),
        "7dbaf74dd6d4c520d31875b7e37a31fade29323a",
        "the recording is from the pin this row's header names"
    );
    let rows = recording["born"].as_array().expect("the born rows");
    assert_eq!(rows.len(), 6, "the recording holds six instants");

    // The instant the oracle stamped its own answering bot with, and the text
    // the pin's NPC arm read back off that bot: the two together are what the
    // route test drives and what this test binds, and the binding is checked
    // here rather than assumed, because the route test compares the field's two
    // neighbours and not the field.
    let scenario = recording["scenarios"]
        .as_array()
        .expect("the scenarios")
        .iter()
        .find(|scenario| scenario["name"].as_str() == Some("bot-text-and-picture"))
        .expect("the recording answers a bot with text and a picture");
    let taken = recording["born_ms"]
        .as_i64()
        .expect("the instant the oracle stamped");
    let stamped = rows
        .iter()
        .find(|row| row["unix_ms"].as_i64() == Some(taken))
        .expect("the stamped instant is one of the six rows");
    assert_eq!(
        scenario["born_kept"]
            .as_str()
            .expect("the text the arm read"),
        stamped["text"].as_str().expect("the recorded text"),
        "the pin's answering bot carried the row's own text at the row's own \
         instant, so the six rows are the route's and not a table beside it"
    );

    let mut scene = bare_scene();
    let bot = create_npc(
        &mut scene,
        npc_input(
            Some(Uuid::from_u128(Q885_BOT)),
            "Lane",
            "Bot",
            [130.0, 130.0, 25.0],
        ),
    )
    .expect("the NPC module seats the bot");
    let seated = scene.presences.get(&bot).expect("the bot is seated");
    assert_eq!(
        seated.presence,
        crate::npc::PresenceType::Npc,
        "the arm's second test, `p.IsNPC` (1648)"
    );
    assert!(
        !seated.body.child_agent(),
        "and the first, `FindPresence`'s `!IsChildAgent` (1960)"
    );

    for row in rows {
        let unix_ms = row["unix_ms"].as_i64().expect("the instant");
        let text = row["text"].as_str().expect("the recorded text");
        scene.npcs.get_mut(&bot).expect("the record").born_ms = unix_ms;
        let (reply, done) = pending();
        assert!(answer(
            Request::AvatarProperties { target: bot, reply },
            &mut scene,
            None,
            &[],
            0,
            no_physics(),
            None,
        ));
        let profile = done
            .blocking_wait()
            .unwrap()
            .expect("a seated root bot is what the arm answers");
        assert_eq!(
            profile.born, text,
            "the lookup did not answer the recording's text for {unix_ms}"
        );
    }
}
