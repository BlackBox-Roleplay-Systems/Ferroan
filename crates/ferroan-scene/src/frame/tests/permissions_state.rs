// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q809's permission question on the frame's own request channel: the two
//! scene calls the bindings carry (`REQUEST_PERMISSIONS` 80900,
//! `GET_PERMISSIONS` 80901) driven through `Request::ScriptScene`, the entry
//! the bridge's part owner serves (D39), and the viewer's answer driven
//! through the inbound post `ScriptAnswerYes` rides, against a stored part
//! carrying a script item and a logged-in root agent.
//!
//! The cases are the pin's branches, each read off the observable the branch
//! leaves: the question's five fields on the granter's feed, the request-time
//! revoke of the take-controls bit for another avatar, the absent granter's
//! end-everything plus the pin's 200 ms pause, the zero mask's and the zero
//! agent key's two legs of the same branch, the answer's AND against the
//! requested mask, an answer from another agent writing nothing, an answer
//! naming another part writing nothing, a "no" leaving the answering agent as
//! the granter with a zero mask, a second request replacing the mask an answer
//! is cut against, and `llGetPermissions` reading the word the answer wrote —
//! the one place the grant is read, which is the row's fourth bullet. Two of
//! the cases are bounds rather than branches, and both are Ferroan's own: the
//! open-question cap, which the pin reaches nowhere and bounds nowhere, and
//! the sweep of a departed granter's question before that cap bites.
//!
//! Six cases are not branch cases at all. Each composes the region-start
//! harness `controls_state.rs` already drives (682-724 to start one and 954
//! factored out) with this file's viewer and answer, starts a real script on
//! the frame's real thread, and observes what comes out of that script's own
//! handlers — the delivery the branch cases above cannot see, a frame with no
//! script thread answering `post_run_time_permissions` at its `script_clock`
//! guard. They are the granted answer, the sitter's implicit grant, the
//! attachment wearer's implicit grant, a sitter's refusal of a bit its
//! implicit mask does not carry, the script reset's clear
//! (`a_script_reset_ends_the_grant_an_answer_wrote_and_posts_no_event`) and
//! the state change that ends nothing
//! (`a_state_change_leaves_the_grant_and_the_open_question_standing`): the
//! pin's `OnScriptReset` (691-697) and `OnStateChange` (704), with the guard
//! at 829 between them.
//!
//! Two frame cases read the same clear at the frame's door, raising
//! `Request::PermsEnd` the way the drive's reset arm raises it through the
//! bridge — `a_reset_ends_the_open_question_the_grant_and_the_taken_controls`
//! for the three things it ends and `a_reset_naming_no_item_ends_no_question_and_writes_no_grant`
//! for its null item.
//!
//! The pin's bodies are `LSLSystemAPI.cs` 3324-3404 (`llRequestPermissions`),
//! 3301-3322 (`handleScriptAnswer`), 3413-3419 (`llGetPermissions`),
//! 3472-3502 (`EndPermissions`), 3238-3264 (`GetImplicitPermissions`) and
//! 3266-3285 (`RequestImplicitPermissions`) at Pin10 `7dbaf74dd6`, with
//! `LLClientView.SendScriptQuestion` 12481-12499.
//!
//! The pin's two implicit-grant legs — an attachment's wearer and a sitter
//! anywhere on the linkset — have cases here: the sitter through the viewer
//! pipeline's own `sit_request` door (Q198a), and the wearer through the
//! frame's test-only `admit_attachment` door onto `Scene::add_attachment`,
//! the one place Ferroan writes both halves of the attach and whose
//! production handlers are P2.13c/d/e. What stays pending is the row's
//! oracle recording and its live scenario, Q809b's, in
//! [docs/found/Q809.md](../../../../../docs/found/Q809.md).

use super::*;
use ferroan_scripting::{RegionEvent, RegionNote, SceneArgs, SceneOwner, ScriptThread};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use uuid::Uuid;

/// The longest the tests wait for a frame answer.
const PERM_WAIT: Duration = Duration::from_secs(30);

/// The recorded part, item, granter and second agent of the tests, distinct
/// from every other set's.
const PERM_PART: u128 = 0x8090_0001;
const PERM_ITEM: u128 = 0x8090_0011;
const PERM_GRANTER: u128 = 0x8090_0021;
const PERM_OTHER: u128 = 0x8090_0031;
/// The cap's case's own part and item bases. Counting 65 up from `PERM_PART`
/// and `PERM_ITEM` would land on `PERM_GRANTER` and `PERM_OTHER`, so the case
/// that needs 65 of each carries its own hundred.
const PERM_CAP_PART: u128 = 0x8091_0001;
const PERM_CAP_ITEM: u128 = 0x8092_0001;
/// The owner every part carries (Program.cs `Owner`).
const PERM_OWNER: u128 = 0x3333;

/// The open-question cap the limit file documents: `region.perms-open-questions`
/// at 64 (`docs/limits/region.perms-open-questions.md`). A literal and not
/// `scene_permissions`'s own `QUESTIONS_CAP`, which is private, so the case's
/// witness is that the bound the document names is the bound the code applies:
/// a change to either turns this red instead of moving with the other.
const PERM_CAP: usize = 64;

/// `SlConst.PERMISSION_TAKE_CONTROLS` (SlConst.cs 218 at Pin10).
const PERM_TAKE: i32 = 4;
/// `SlConst.PERMISSION_TRIGGER_ANIMATION` (SlConst.cs 221 at Pin10).
const PERM_TRIGGER: i32 = 16;
/// `SlConst.PERMISSION_ATTACH` (SlConst.cs 211 at Pin10): the bit only the
/// attachment wearer's implicit mask carries, so a sitter asking it is put
/// to the question like any other avatar.
const PERM_ATTACH: i32 = 32;

fn part_uuid() -> Uuid {
    Uuid::from_u128(PERM_PART)
}

fn item_uuid() -> Uuid {
    Uuid::from_u128(PERM_ITEM)
}

fn granter_uuid() -> Uuid {
    Uuid::from_u128(PERM_GRANTER)
}

fn other_uuid() -> Uuid {
    Uuid::from_u128(PERM_OTHER)
}

/// One stored part holding the script item under the test's id, with the
/// grant the case names — the pin's `ApiCallRig.Grant` writes the two words
/// the same way (ApiCallRig.cs 59-64), and Q476's replay injects them here.
///
/// The owner is a parameter because the end-to-end case's script asks with
/// `llGetOwner()` the way the pin's own permission session does
/// (`crates/ferroan-scripting/src/permissions.rs` 418), and the question has to
/// reach a viewer that is logged in, so that case's owner is the granter; the
/// cases above pass `PERM_OWNER`, which is no agent and has no presence.
fn perm_part_owned(granter: Uuid, mask: i32, owner: Uuid) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = part_uuid();
    part.owner_id = owner;
    part.name = "Q809 part".to_owned();
    let mut script = crate::xml::blank_item(1);
    script.item_id = item_uuid();
    script.inv_type = crate::region_start::INV_TYPE_LSL;
    script.asset_type = crate::stored_scene::ASSET_TYPE_LSL_TEXT;
    script.running = true;
    script.perms_granter = granter;
    script.perms_mask = mask;
    part.items.push(script);
    part
}

fn perm_frame(granter: Uuid, mask: i32) -> TerrainFrame {
    perm_frame_owned(granter, mask, Uuid::from_u128(PERM_OWNER))
}

/// The frame the end-to-end case builds: the same stored part and item, owned
/// by a viewer that is logged in, so the script's own `llGetOwner()` ask has
/// somewhere to go.
fn perm_frame_owned(granter: Uuid, mask: i32, owner: Uuid) -> TerrainFrame {
    TerrainFrame::with_objects(
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![perm_part_owned(granter, mask, owner)],
        }]),
        None,
    )
    .expect("the frame starts")
}

/// Attach, log in and arrive the test's agent as a root, and drain the
/// arrival's packets so a case reads only the question it caused.
fn rooted(frame: &TerrainFrame, agent: Uuid) -> Arc<ViewerFeed> {
    let feed = frame.new_feed();
    let seeds = Arc::new(AtomicBool::new(false));
    let link = ViewerLink {
        feed: Arc::clone(&feed),
        seeds_sent: Arc::clone(&seeds),
        circuit_open: Arc::new(AtomicBool::new(true)),
        look: look_of(&agent.as_u128().to_string()),
        teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
        rights: DeleteRights::default(),
        god: crate::GodController::default(),
    };
    frame
        .attach(agent, link)
        .expect("the frame is running")
        .blocking_wait()
        .expect("the viewer attached");
    seeds.store(true, Ordering::Release);
    frame.handshake_reply(agent, 0x7).expect("the handshake");
    login(frame, agent, pose_at([128.0, 128.0, 25.0]));
    reuse(frame, agent);
    wait_frames(frame, 2);
    feed.take_avatar_packets(usize::MAX);
    feed
}

/// One scene call against the test's part and item.
fn perm_call(func: i32, args: SceneArgs) -> SceneCall {
    SceneCall {
        func,
        session: SessionId::Item(item_uuid()),
        owner: SceneOwner::Part(part_uuid()),
        item: Some(item_uuid()),
        args,
    }
}

/// A request for `agent`'s key and `mask`, the two arguments the binding
/// carries (`args=ki`).
fn request_args(agent: Uuid, mask: i32) -> SceneArgs {
    SceneArgs {
        texts: vec![agent.to_string().into_bytes()],
        ints: vec![mask],
        ..SceneArgs::default()
    }
}

/// The answer the frame's loop gave, the way the bridge's part owner takes it.
fn perm_answer(frame: &TerrainFrame, call: SceneCall) -> SceneAnswer {
    let (tx, rx) = std::sync::mpsc::channel();
    frame
        .request(Request::ScriptScene { call, reply: tx })
        .expect("the frame is running");
    rx.recv_timeout(PERM_WAIT)
        .expect("the frame did not answer")
}

/// One `ScriptQuestion` off the feed, as the pin's five fields
/// (`LLClientView.cs` 12484-12488). A struct and not the tuple of five those
/// fields would make: an index into a tuple says nothing about which field it
/// is, and clippy's `type_complexity` refuses the tuple under this workspace's
/// `-D warnings`.
#[derive(Debug)]
struct Question {
    task_id: Uuid,
    item_id: Uuid,
    object_name: Vec<u8>,
    object_owner: Vec<u8>,
    questions: i32,
}

/// The `ScriptQuestion` packets the feed holds, in queue order.
fn questions_of(feed: &ViewerFeed) -> Vec<Question> {
    feed.take_avatar_packets(usize::MAX)
        .into_iter()
        .filter_map(|packet| match packet {
            AvatarPacket::ScriptQuestion(packet) => Some(packet),
            _ => None,
        })
        .map(|packet| Question {
            task_id: packet.data.task_id,
            item_id: packet.data.item_id,
            object_name: packet.data.object_name,
            object_owner: packet.data.object_owner,
            questions: packet.data.questions,
        })
        .collect()
}

/// The stored item's grant, read back after a write.
fn perm_grant(frame: &TerrainFrame) -> (Uuid, i32) {
    let local = frame
        .local_id_of_uuid(part_uuid())
        .expect("the stored part resolved");
    frame
        .objects
        .part_item_grant(local, item_uuid())
        .expect("the item carries a grant row")
}

/// The viewer's answer, applied in frame order like the inbound post the
/// circuit raises. The task id is the asking **part's** UUID and not the item's:
/// the pin's `taskID != m_host.UUID` (3303) compares against the part, and the
/// registry stores the part's UUID for exactly that, so an answer carrying the
/// item here would be refused by the test's own harness rather than by the code.
fn answer(frame: &TerrainFrame, agent: Uuid, questions: i32) {
    frame
        .script_answer(agent, part_uuid(), item_uuid(), questions)
        .expect("the frame is running");
    wait_frames(frame, 2);
}

/// The granter's request opens one question, and the packet carries the pin's
/// five fields: the part's UUID as the task, the item, the root part's name,
/// the owner's key text and the requested mask (`LSLSystemAPI.cs` 3401-3403,
/// `LLClientView.cs` 12484-12488).
#[test]
fn a_request_from_the_granter_opens_one_question_with_the_pins_five_fields() {
    // A non-zero seed: a zero mask cannot tell "the request left the grant alone"
    // from "the request wrote a zero mask over the granter's", and the case's
    // last assertion is that it left both words alone.
    let frame = perm_frame(granter_uuid(), PERM_TRIGGER);
    let feed = rooted(&frame, granter_uuid());
    let answer = perm_answer(
        &frame,
        perm_call(
            SCENE_REQUEST_PERMISSIONS,
            request_args(granter_uuid(), PERM_TAKE | PERM_TRIGGER),
        ),
    );
    assert_eq!(answer, SceneAnswer::Value(SceneValue::Void));
    let mut questions = questions_of(&feed);
    assert_eq!(questions.len(), 1, "one question per request");
    let Question {
        task_id: task,
        item_id: item,
        object_name: name,
        object_owner: owner,
        questions: mask,
    } = questions.remove(0);
    assert_eq!(task, part_uuid(), "the task is the asking part");
    assert_eq!(item, item_uuid());
    // Both texts go through `text_field_with`, the port of
    // `Util.StringToBytes256` → `Utils.StringToBytes(str, 255)`, which appends
    // one NUL after the text (`create_update.rs`'s own doc for the helper).
    assert_eq!(name, b"Q809 part\0".to_vec(), "the root part's name");
    let mut owner_text = Uuid::from_u128(PERM_OWNER).to_string().into_bytes();
    owner_text.push(0);
    assert_eq!(
        owner, owner_text,
        "the owner's key text and its NUL: Ferroan's frame holds no user-account service, so the pin's own null lookup stands"
    );
    assert_eq!(mask, PERM_TAKE | PERM_TRIGGER);
    // The grant is untouched by the request alone (3356-3357 revokes only for
    // another avatar or a request without the take-controls bit, and neither
    // holds: the granter is the asker and the mask carries the bit).
    assert_eq!(perm_grant(&frame), (granter_uuid(), PERM_TRIGGER));
}

/// Another avatar's request revokes the take-controls bit before it asks
/// (3356-3357), and the pin proceeds after the revoke rather than returning.
#[test]
fn a_request_from_another_avatar_revokes_the_take_controls_bit_first() {
    let frame = perm_frame(granter_uuid(), PERM_TAKE | PERM_TRIGGER);
    let feed = rooted(&frame, other_uuid());
    let answer = perm_answer(
        &frame,
        perm_call(
            SCENE_REQUEST_PERMISSIONS,
            request_args(other_uuid(), PERM_TRIGGER),
        ),
    );
    assert_eq!(answer, SceneAnswer::Value(SceneValue::Void));
    assert_eq!(
        perm_grant(&frame),
        (granter_uuid(), PERM_TRIGGER),
        "the bit gone, the rest of the mask and the granter kept: EndPermissions zeroes the granter only when the mask reaches zero"
    );
    let questions = questions_of(&feed);
    assert_eq!(questions.len(), 1, "the request still asks");
    assert_eq!(questions[0].questions, PERM_TRIGGER);
}

/// An absent granter ends every permission, posts the zero mask and leaves the
/// pin's 200 ms pause on the call (3362-3371).
#[test]
fn an_absent_granter_ends_every_permission_and_answers_with_the_pins_pause() {
    let frame = perm_frame(granter_uuid(), PERM_TAKE | PERM_TRIGGER);
    // Nobody logs in, so the requested agent has no presence.
    let answer = perm_answer(
        &frame,
        perm_call(
            SCENE_REQUEST_PERMISSIONS,
            request_args(other_uuid(), PERM_TAKE | PERM_TRIGGER),
        ),
    );
    assert_eq!(
        answer,
        SceneAnswer::ValueDelayed {
            value: SceneValue::Void,
            sleep_ms: 200,
            shout: None,
        },
        "the pin's ScriptSleep(200) at 3366"
    );
    assert_eq!(
        perm_grant(&frame),
        (Uuid::nil(), 0),
        "EndPermissions(ALL_PERMISSIONS) zeroes both words"
    );
}

/// The zero agent and the zero mask end every permission and post the zero
/// mask, with no question and no pause (3345-3352).
#[test]
fn a_zero_mask_request_ends_every_permission_and_sends_no_question() {
    let frame = perm_frame(granter_uuid(), PERM_TAKE | PERM_TRIGGER);
    let feed = rooted(&frame, granter_uuid());
    let answer = perm_answer(
        &frame,
        perm_call(SCENE_REQUEST_PERMISSIONS, request_args(Uuid::nil(), 0)),
    );
    assert_eq!(answer, SceneAnswer::Value(SceneValue::Void));
    assert_eq!(perm_grant(&frame), (Uuid::nil(), 0));
    assert!(
        questions_of(&feed).is_empty(),
        "the zero branch posts and returns before the question"
    );
}

/// The zero agent on its own leg. The pin tests `agent == UUID.Zero ||
/// perm == 0` at 3345 and either leg takes the same branch (3345-3352), and
/// the case above reaches it through both legs at once, so it cannot tell the
/// two apart: drop the agent's test and that case still passes, because the
/// mask is zero too. This one asks a live mask with a zero agent key and a
/// granter logged in and present, which is what a script's
/// `llRequestPermissions(ZERO, mask)` sends, so a wrong implementation that
/// drops the agent's test falls through to the presence check at 3362, finds
/// no presence for the nil agent and answers with the pin's `ScriptSleep(200)`
/// pause instead of the silent return. The two answers are different enum
/// variants, so the case reddens on the answer alone.
#[test]
fn a_zero_agent_key_with_a_live_mask_ends_every_permission_and_sends_no_question() {
    let frame = perm_frame(granter_uuid(), PERM_TAKE | PERM_TRIGGER);
    let feed = rooted(&frame, granter_uuid());
    let answer = perm_answer(
        &frame,
        perm_call(
            SCENE_REQUEST_PERMISSIONS,
            request_args(Uuid::nil(), PERM_TAKE | PERM_TRIGGER),
        ),
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "the pin's silent return at 3352, not the absent granter's pause at 3366"
    );
    assert_eq!(
        perm_grant(&frame),
        (Uuid::nil(), 0),
        "EndPermissions(ALL_PERMISSIONS) zeroes both words"
    );
    assert!(
        questions_of(&feed).is_empty(),
        "the zero-agent leg returns before the presence check at 3362"
    );
}

/// The answer writes the AND-ed word with the answering agent as the granter,
/// and `llGetPermissions` reads that same word back — the row's fourth bullet,
/// the grant written and read in one place (3314-3320, 3413-3419).
#[test]
fn an_answer_writes_the_masked_word_and_llgetpermissions_reads_it() {
    let frame = perm_frame(Uuid::nil(), 0);
    let feed = rooted(&frame, granter_uuid());
    perm_answer(
        &frame,
        perm_call(
            SCENE_REQUEST_PERMISSIONS,
            request_args(granter_uuid(), PERM_TAKE | PERM_TRIGGER),
        ),
    );
    questions_of(&feed);
    assert_eq!(
        perm_answer(
            &frame,
            perm_call(SCENE_GET_PERMISSIONS, SceneArgs::default()),
        ),
        SceneAnswer::Value(SceneValue::Int(0)),
        "the mask is still zero before the answer"
    );
    answer(&frame, granter_uuid(), PERM_TAKE | PERM_TRIGGER);
    assert_eq!(
        perm_grant(&frame),
        (granter_uuid(), PERM_TAKE | PERM_TRIGGER)
    );
    assert_eq!(
        perm_answer(
            &frame,
            perm_call(SCENE_GET_PERMISSIONS, SceneArgs::default())
        ),
        SceneAnswer::Value(SceneValue::Int(PERM_TAKE | PERM_TRIGGER)),
        "the reader answers the word the answer wrote"
    );
}

/// An extra bit in the answer is not a grant (3313-3314), and a "no" — a word
/// lacking every requested bit — leaves the answering agent as the granter with
/// a zero mask, which is what `PermsChange` writes verbatim (3214-3215).
#[test]
fn an_extra_bit_in_the_answer_is_not_a_grant_and_a_no_writes_a_zero_mask() {
    let frame = perm_frame(Uuid::nil(), 0);
    let feed = rooted(&frame, granter_uuid());
    perm_answer(
        &frame,
        perm_call(
            SCENE_REQUEST_PERMISSIONS,
            request_args(granter_uuid(), PERM_TAKE),
        ),
    );
    questions_of(&feed);
    // 32768 was not asked for: the AND leaves only the take-controls bit.
    answer(&frame, granter_uuid(), PERM_TAKE | PERM_OVERRIDE_ANIMATIONS);
    assert_eq!(
        perm_grant(&frame),
        (granter_uuid(), PERM_TAKE),
        "the extra bit is cut"
    );

    let frame = perm_frame(Uuid::nil(), 0);
    let feed = rooted(&frame, granter_uuid());
    perm_answer(
        &frame,
        perm_call(
            SCENE_REQUEST_PERMISSIONS,
            request_args(granter_uuid(), PERM_TAKE),
        ),
    );
    questions_of(&feed);
    answer(&frame, granter_uuid(), 0);
    assert_eq!(
        perm_grant(&frame),
        (granter_uuid(), 0),
        "a \"no\" leaves the answering agent as the granter with the zero mask"
    );
}

/// An answer from an agent the question did not go to writes nothing, and the
/// question stays open for the one it went to (3309).
#[test]
fn an_answer_from_another_agent_writes_nothing() {
    let frame = perm_frame(Uuid::nil(), 0);
    let feed = rooted(&frame, granter_uuid());
    rooted(&frame, other_uuid());
    perm_answer(
        &frame,
        perm_call(
            SCENE_REQUEST_PERMISSIONS,
            request_args(granter_uuid(), PERM_TAKE),
        ),
    );
    questions_of(&feed);
    answer(&frame, other_uuid(), PERM_TAKE);
    assert_eq!(
        perm_grant(&frame),
        (Uuid::nil(), 0),
        "a stranger's yes installs nothing"
    );
    // The granter's own answer still lands, so the first was refused and not
    // consumed.
    answer(&frame, granter_uuid(), PERM_TAKE);
    assert_eq!(perm_grant(&frame), (granter_uuid(), PERM_TAKE));
}

/// An answer whose task names another part writes nothing (3303).
#[test]
fn an_answer_naming_another_part_writes_nothing() {
    let frame = perm_frame(Uuid::nil(), 0);
    let feed = rooted(&frame, granter_uuid());
    perm_answer(
        &frame,
        perm_call(
            SCENE_REQUEST_PERMISSIONS,
            request_args(granter_uuid(), PERM_TAKE),
        ),
    );
    questions_of(&feed);
    frame
        .script_answer(
            granter_uuid(),
            Uuid::from_u128(0x8090_0099),
            item_uuid(),
            PERM_TAKE,
        )
        .expect("the frame is running");
    wait_frames(&frame, 2);
    assert_eq!(
        perm_grant(&frame),
        (Uuid::nil(), 0),
        "the task is compared against the question's own"
    );
}

/// A second request always sends a second question and overwrites the
/// requested mask, so an answer is cut against the *later* one (3390-3400):
/// the registry is keyed by the item and the insert replaces, which is the
/// pin's one `m_requestedPerms` per script instance.
///
/// The cap on the registry (`region.perms-open-questions`) has its own case
/// below, on 65 stored parts; what this one shows is that a second request on
/// the *same* item does not spend a second slot, the registry being keyed by
/// the item.
#[test]
fn a_second_request_replaces_the_mask_an_answer_is_cut_against() {
    let frame = perm_frame(Uuid::nil(), 0);
    let feed = rooted(&frame, granter_uuid());
    perm_answer(
        &frame,
        perm_call(
            SCENE_REQUEST_PERMISSIONS,
            request_args(granter_uuid(), PERM_TAKE | PERM_TRIGGER),
        ),
    );
    perm_answer(
        &frame,
        perm_call(
            SCENE_REQUEST_PERMISSIONS,
            request_args(granter_uuid(), PERM_TAKE),
        ),
    );
    let questions = questions_of(&feed);
    assert_eq!(
        questions.len(),
        2,
        "a second request always asks again rather than reusing the wait"
    );
    assert_eq!(questions[0].questions, PERM_TAKE | PERM_TRIGGER);
    assert_eq!(questions[1].questions, PERM_TAKE);
    // The answer names both bits; the registry holds the later, smaller mask,
    // so the trigger bit is cut and only the take-controls bit is granted.
    answer(&frame, granter_uuid(), PERM_TAKE | PERM_TRIGGER);
    assert_eq!(
        perm_grant(&frame),
        (granter_uuid(), PERM_TAKE),
        "the answer is AND-ed against the mask the last request asked for"
    );
}

fn cap_part_uuid(index: u128) -> Uuid {
    Uuid::from_u128(PERM_CAP_PART + index)
}

fn cap_item_uuid(index: u128) -> Uuid {
    Uuid::from_u128(PERM_CAP_ITEM + index)
}

/// One stored part of the cap's case, under its own id: the registry is keyed
/// by the item, so reaching the cap needs that many items and no answer to any
/// of them.
fn cap_part(index: u128) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = cap_part_uuid(index);
    part.owner_id = Uuid::from_u128(PERM_OWNER);
    part.name = "Q809 cap part".to_owned();
    let mut script = crate::xml::blank_item(1);
    script.item_id = cap_item_uuid(index);
    script.inv_type = crate::region_start::INV_TYPE_LSL;
    script.asset_type = crate::stored_scene::ASSET_TYPE_LSL_TEXT;
    script.running = true;
    // A grant already on the item, so the case's last assertion has something
    // to show untouched: a part seeded with nothing would read `(nil, 0)`
    // whether or not the refused request wrote to it.
    script.perms_granter = granter_uuid();
    script.perms_mask = PERM_TAKE;
    part.items.push(script);
    part
}

/// The cap's case's call: part `index`, item `index`, the same granter and mask
/// every time, so the only thing that differs between the 64th and the 65th is
/// the registry's own length.
fn cap_call(index: u128, agent: Uuid, mask: i32) -> SceneCall {
    SceneCall {
        func: SCENE_REQUEST_PERMISSIONS,
        session: SessionId::Item(cap_item_uuid(index)),
        owner: SceneOwner::Part(cap_part_uuid(index)),
        item: Some(cap_item_uuid(index)),
        args: request_args(agent, mask),
    }
}

/// The stored item's grant at `index` in the cap's frame, whose part and item
/// are under their own bases and so are not what [`perm_grant`] resolves.
fn cap_grant(frame: &TerrainFrame, index: u128) -> (Uuid, i32) {
    let local = frame
        .local_id_of_uuid(cap_part_uuid(index))
        .expect("the stored part resolved");
    frame
        .objects
        .part_item_grant(local, cap_item_uuid(index))
        .expect("the item carries a grant row")
}

/// The open-question cap refuses the request past it, and the refusal is the
/// pin's silent return: no question to the granter and no `run_time_permissions`
/// to the script (`region.perms-open-questions`, which the pin caps nowhere).
///
/// The case is Ferroan's own and not the pin's, so what it pins is the bound and
/// the shape of the refusal rather than a behaviour to match: the first
/// 64 requests each open one question, and the next one leaves the
/// registry, the granter's feed and the stored grant all as they were.
#[test]
fn the_request_past_the_open_question_cap_is_refused_and_sends_no_question() {
    let count = PERM_CAP + 1;
    let groups: Vec<ObjectGroup> = (0..u128::try_from(count).expect("the cap fits"))
        .map(|index| ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![cap_part(index)],
        })
        .collect();
    let frame = TerrainFrame::with_objects(None, Arc::new(groups), None).expect("the frame starts");
    let feed = rooted(&frame, granter_uuid());
    for index in 0..u128::try_from(PERM_CAP).expect("the cap fits") {
        let answer = perm_answer(&frame, cap_call(index, granter_uuid(), PERM_TAKE));
        assert_eq!(answer, SceneAnswer::Value(SceneValue::Void));
    }
    assert_eq!(
        questions_of(&feed).len(),
        PERM_CAP,
        "the cap is reached and not passed"
    );
    let answer = perm_answer(
        &frame,
        cap_call(
            u128::try_from(PERM_CAP).expect("the cap fits"),
            granter_uuid(),
            PERM_TAKE,
        ),
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "the refusal is the pin's silent return"
    );
    assert!(
        questions_of(&feed).is_empty(),
        "the refused request sends no question"
    );
    assert_eq!(
        cap_grant(&frame, u128::try_from(PERM_CAP).expect("the cap fits")),
        (granter_uuid(), PERM_TAKE),
        "the refused request writes no grant either, and the one it addressed is untouched"
    );
}

/// A granter who leaves ends their open questions with the presence, which is
/// the departure seam the review's FIX 2 added: `Request::Remove` retains
/// `perms_questions` keyed to the departing agent, because the pin's
/// `handleConnectionClosed` (3296-3299 at Pin10, subscribed at 3396) ends the
/// wait when the granter's viewer disconnects and leaves the item grant
/// standing. This is the case at the cap: the 64 questions die with the
/// departure, so the region's next live request is admitted rather than
/// refused — without the retain the registry would still hold 64 and the cap
/// would refuse for the region's life, a wedge the pin cannot reach because
/// its two words die with the script instance. The request-time sweep is the
/// backstop for a presence removed through a site that does not retain, and
/// the gone-item case below witnesses that leg.
#[test]
fn a_departed_granters_questions_end_with_their_presence_before_the_cap_bites() {
    let groups: Vec<ObjectGroup> = (0..u128::try_from(PERM_CAP + 1).expect("the cap fits"))
        .map(|index| ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![cap_part(index)],
        })
        .collect();
    let frame = TerrainFrame::with_objects(None, Arc::new(groups), None).expect("the frame starts");
    let feed = rooted(&frame, granter_uuid());
    for index in 0..u128::try_from(PERM_CAP).expect("the cap fits") {
        perm_answer(&frame, cap_call(index, granter_uuid(), PERM_TAKE));
    }
    assert_eq!(
        questions_of(&feed).len(),
        PERM_CAP,
        "the cap is reached, every question to the one granter"
    );
    assert!(
        frame
            .remove(granter_uuid())
            .expect("the frame is running")
            .blocking_wait()
            .expect("the removal answered")
            .is_some(),
        "the granter was a presence for the removal to take"
    );
    // A second viewer asks on an item no request has touched. The sweep runs
    // before the cap, so the region admits it rather than refusing.
    let second = rooted(&frame, other_uuid());
    let answer = perm_answer(
        &frame,
        cap_call(
            u128::try_from(PERM_CAP).expect("the cap fits"),
            other_uuid(),
            PERM_TAKE,
        ),
    );
    assert_eq!(answer, SceneAnswer::Value(SceneValue::Void));
    assert_eq!(
        questions_of(&second).len(),
        1,
        "the departure retained the questions, so the live request is asked and not refused"
    );
    assert_eq!(
        cap_grant(&frame, 0),
        (granter_uuid(), PERM_TAKE),
        "the retain wrote no grant, as the pin's clear does"
    );
}

/// The sweep backstop on the leg the departure retain does not reach: a
/// question whose stored item is gone is stale in the pin's own sense — a gone
/// row reads as the zero grant (3486 and 3499 read the item's two words) — and
/// the request-time sweep drops it before the cap bites. The item is removed
/// through `remove_inventory_item`, the production `osRemoveLinkInventory`
/// edit, while its granter stays logged in, so the entry's part no longer
/// holds its item and the sweep's gone-item leg is the one that fires. Without
/// the drop the registry still holds 64 and the region's next live request is
/// refused for its life.
#[test]
fn the_sweep_drops_a_question_whose_item_is_gone_before_the_cap_bites() {
    let groups: Vec<ObjectGroup> = (0..u128::try_from(PERM_CAP + 1).expect("the cap fits"))
        .map(|index| ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![cap_part(index)],
        })
        .collect();
    let frame = TerrainFrame::with_objects(None, Arc::new(groups), None).expect("the frame starts");
    let feed = rooted(&frame, granter_uuid());
    for index in 0..u128::try_from(PERM_CAP).expect("the cap fits") {
        perm_answer(&frame, cap_call(index, granter_uuid(), PERM_TAKE));
    }
    assert_eq!(
        questions_of(&feed).len(),
        PERM_CAP,
        "the cap is reached, every question to the one granter"
    );
    // Remove the stored item of entry 0 while its granter stays logged in: the
    // entry's part no longer holds its item, so the gone-item leg is stale.
    let local = frame
        .local_id_of_uuid(cap_part_uuid(0))
        .expect("the stored part resolved");
    assert!(
        frame.objects.remove_inventory_item(local, cap_item_uuid(0)),
        "the item was on the part for the removal to take"
    );
    // A second viewer asks on an item no request has touched. The sweep drops
    // the gone item's entry before the cap, so the region admits it.
    let second = rooted(&frame, other_uuid());
    let answer = perm_answer(
        &frame,
        cap_call(
            u128::try_from(PERM_CAP).expect("the cap fits"),
            other_uuid(),
            PERM_TAKE,
        ),
    );
    assert_eq!(answer, SceneAnswer::Value(SceneValue::Void));
    assert_eq!(
        questions_of(&second).len(),
        1,
        "the gone item's question was swept, so the live request is asked and not refused"
    );
}

/// A granter who leaves and comes back cannot answer the question their
/// departure cleared. The pin ends the wait when the granter's viewer
/// disconnects — `handleConnectionClosed` (`LSLSystemAPI.cs` 3296-3299 at Pin10
/// `7dbaf74dd6`, subscribed at 3396 beside the wait) through
/// `ClearWaitingForScriptAnswer` (3288-3294) — and leaves the item grant
/// standing, so `Request::Remove` retains this agent's questions and writes no
/// grant. This is the departure seam the sweep case does not cover: the same
/// granter back, answering the dialog the pin has already unsubscribed. Without
/// the retain the answer still matches the open question and writes the granted
/// mask over the seed.
#[test]
fn a_granter_who_departs_and_returns_cannot_answer_the_question_they_left() {
    let frame = perm_frame(granter_uuid(), PERM_TRIGGER);
    let _feed = rooted(&frame, granter_uuid());
    let opened = perm_answer(
        &frame,
        perm_call(
            SCENE_REQUEST_PERMISSIONS,
            request_args(granter_uuid(), PERM_TAKE),
        ),
    );
    assert_eq!(opened, SceneAnswer::Value(SceneValue::Void));
    assert!(
        frame
            .remove(granter_uuid())
            .expect("the frame is running")
            .blocking_wait()
            .expect("the removal answered")
            .is_some(),
        "the granter was a presence for the removal to take"
    );
    // The same granter comes back and answers the dialog the pin has already
    // unsubscribed.
    let _returned = rooted(&frame, granter_uuid());
    answer(&frame, granter_uuid(), PERM_TAKE);
    assert_eq!(
        perm_grant(&frame),
        (granter_uuid(), PERM_TRIGGER),
        "the departure cleared the question, so the returned granter's answer writes no grant and the seed grant stands"
    );
}

/// `end_permissions`' release leg, which the permission flow reaches and no
/// case above gives a registration to: a granted take registers the item's
/// controls on the granter's presence, and a "no" answer — a mask that lacks
/// the take bit — ends the permission before writing (3315-3316), so the
/// holder scan finds the granter, the pin's two `SendTakeControls` packets
/// leave and the registration goes (6657-6674). `controls_state.rs`'s release
/// case drives `scene_release_controls`' own copy of the same pin logic and
/// not this one, so without this witness a wrong implementation that skipped
/// the unregistration here would stay green.
#[test]
fn a_no_answer_releases_the_controls_registered_on_the_granted_item() {
    let frame = perm_frame(granter_uuid(), PERM_TAKE | PERM_TRIGGER);
    let feed = rooted(&frame, granter_uuid());
    // The granter asks for the take bit and the question opens.
    let opened = perm_answer(
        &frame,
        perm_call(
            SCENE_REQUEST_PERMISSIONS,
            request_args(granter_uuid(), PERM_TAKE),
        ),
    );
    assert_eq!(opened, SceneAnswer::Value(SceneValue::Void));
    // A granted take registers the item's controls on the granter's presence.
    let take = perm_answer(
        &frame,
        perm_call(
            SCENE_TAKE_CONTROLS,
            SceneArgs {
                ints: vec![crate::controls::CONTROL_FWD as i32, 1, 0],
                ..SceneArgs::default()
            },
        ),
    );
    assert!(matches!(take, SceneAnswer::Value(SceneValue::Void)));
    let registered = frame
        .control_state(granter_uuid())
        .expect("the frame is running")
        .blocking_wait()
        .expect("the state was read")
        .expect("the agent is logged in");
    assert!(
        !registered.registrations.is_empty(),
        "the take registered the item before the answer"
    );
    // Drain the take's three packets so the release's two are the only ones read.
    feed.take_avatar_packets(usize::MAX);
    // A "no" answer — a mask without the take bit — ends the permission.
    answer(&frame, granter_uuid(), PERM_TRIGGER);
    let released = frame
        .control_state(granter_uuid())
        .expect("the frame is running")
        .blocking_wait()
        .expect("the state was read")
        .expect("the agent is logged in");
    assert!(
        released.registrations.is_empty(),
        "the no answer released the registered controls"
    );
    let packets = feed
        .take_avatar_packets(usize::MAX)
        .into_iter()
        .filter(|packet| matches!(packet, AvatarPacket::ScriptControlChange(_)))
        .count();
    assert_eq!(
        packets, 2,
        "the release sent the pin's two deregistration packets (6661-6662)"
    );
}

/// The permission end a script reset asks for, read at the frame's own door:
/// `Request::PermsEnd` is what `ferroan_scene_end_permissions` raises through
/// the bridge, so this is the frame half of the reset's clear and the
/// end-to-end case below is the half that proves the drive raises it.
///
/// The pin's `OnScriptReset` (691-697 at Pin10 `7dbaf74dd6`) ends three things
/// and no case above ends them together. `CancelPermissionRequests` (837, under
/// the guard at 829) drops the open question, which is the reason the pin's own
/// comment at 3308 gives for an answer after a reset writing nothing;
/// `EndPermissions(ALL_PERMISSIONS, releaseControls: true, forgetControls: true)`
/// (695, 3472-3502) then lets go of the controls the grant took and zeroes its
/// two words. So this case opens a question, takes the controls under a grant
/// that answers for it, raises the end and reads all three observables: the
/// reply, which is what ends the drive's wait and lets its next slice run the
/// fresh `state_entry`; the grant and the registration gone; and the late answer
/// writing nothing, the question having gone with the reset.
#[test]
fn a_reset_ends_the_open_question_the_grant_and_the_taken_controls() {
    // The seed carries the take bit the item is granted below: `llTakeControls`
    // needs it (3356-3357's revoke is what strips it from a request that asks
    // without), and the reset has to zero a grant that is not already zero.
    let frame = perm_frame(granter_uuid(), PERM_TAKE | PERM_TRIGGER);
    let feed = rooted(&frame, granter_uuid());
    // The granter asks for the take bit and the question opens against it.
    let opened = perm_answer(
        &frame,
        perm_call(
            SCENE_REQUEST_PERMISSIONS,
            request_args(granter_uuid(), PERM_TAKE),
        ),
    );
    assert_eq!(opened, SceneAnswer::Value(SceneValue::Void));
    // A granted take registers the item's controls on the granter's presence,
    // the shape `a_no_answer_releases_the_controls_registered_on_the_granted_item`
    // sets up and then answers away.
    let take = perm_answer(
        &frame,
        perm_call(
            SCENE_TAKE_CONTROLS,
            SceneArgs {
                ints: vec![crate::controls::CONTROL_FWD as i32, 1, 0],
                ..SceneArgs::default()
            },
        ),
    );
    assert!(matches!(take, SceneAnswer::Value(SceneValue::Void)));
    let registered = frame
        .control_state(granter_uuid())
        .expect("the frame is running")
        .blocking_wait()
        .expect("the state was read")
        .expect("the agent is logged in");
    assert!(
        !registered.registrations.is_empty(),
        "the take registered the item before the reset"
    );
    // The take's packets are drained so the release's two are the only ones read.
    feed.take_avatar_packets(usize::MAX);

    // The reset's end, raised the way the drive's reset arm raises it: from the
    // script thread, through the bridge, answered on the frame's thread.
    let (tx, rx) = std::sync::mpsc::channel();
    frame
        .request(Request::PermsEnd {
            owner: SceneOwner::Part(part_uuid()),
            item: Some(item_uuid()),
            reply: tx,
        })
        .expect("the frame is running");
    rx.recv_timeout(PERM_WAIT)
        .expect("the frame answered the reset's end, which is what ends the drive's wait");

    assert_eq!(
        perm_grant(&frame),
        (Uuid::nil(), 0),
        "EndPermissions(ALL_PERMISSIONS) zeroed both words (3498-3501)"
    );
    let released = frame
        .control_state(granter_uuid())
        .expect("the frame is running")
        .blocking_wait()
        .expect("the state was read")
        .expect("the agent is logged in");
    assert!(
        released.registrations.is_empty(),
        "the release leg let go of the controls the grant took"
    );
    let packets = feed
        .take_avatar_packets(usize::MAX)
        .into_iter()
        .filter(|packet| matches!(packet, AvatarPacket::ScriptControlChange(_)))
        .count();
    assert_eq!(
        packets, 2,
        "the release sent the pin's two deregistration packets (6661-6662)"
    );

    // The question went with it, so the granter's answer to the dialog the pin
    // has unsubscribed writes nothing and the zeroed grant stands.
    answer(&frame, granter_uuid(), PERM_TAKE);
    assert_eq!(
        perm_grant(&frame),
        (Uuid::nil(), 0),
        "the reset dropped the question, so the answer writes nothing (3308-3309)"
    );
}

/// The end's null-item leg: the drive's thread can run with no script item in
/// its context, and the pin's `EndPermissions` returns at 3497 on `item == null`
/// — with the question already dropped, since `CancelPermissionRequests` (837)
/// sits outside the `WhileHeld` that wraps the release's other legs (830-838).
/// So an end naming no script names nothing: the grant stands and the question
/// survives to be answered.
#[test]
fn a_reset_naming_no_item_ends_no_question_and_writes_no_grant() {
    let frame = perm_frame(granter_uuid(), PERM_TRIGGER);
    let _feed = rooted(&frame, granter_uuid());
    let opened = perm_answer(
        &frame,
        perm_call(
            SCENE_REQUEST_PERMISSIONS,
            request_args(granter_uuid(), PERM_TAKE),
        ),
    );
    assert_eq!(opened, SceneAnswer::Value(SceneValue::Void));
    let (tx, rx) = std::sync::mpsc::channel();
    frame
        .request(Request::PermsEnd {
            owner: SceneOwner::Part(part_uuid()),
            item: None,
            reply: tx,
        })
        .expect("the frame is running");
    rx.recv_timeout(PERM_WAIT)
        .expect("the frame answered the itemless end");
    assert_eq!(
        perm_grant(&frame),
        (granter_uuid(), PERM_TRIGGER),
        "an end naming no script ends no grant"
    );
    // The question stands, so the granter's answer still writes the asked mask.
    answer(&frame, granter_uuid(), PERM_TAKE);
    assert_eq!(
        perm_grant(&frame),
        (granter_uuid(), PERM_TAKE),
        "the question outlived the itemless end, so the answer writes the grant"
    );
}

/// Every note the sink has already handed over — the read
/// `controls_state.rs` 535-547 makes, which is private to that module: a
/// synchronous drive leaves its notes in the channel before its reply.
fn drain_notes(rx: &std::sync::mpsc::Receiver<RegionNote>) -> Vec<HostSay> {
    let mut says = Vec::new();
    while let Ok(note) = rx.try_recv() {
        match note {
            RegionNote::Says(batch) => says.extend(batch),
            RegionNote::Ran(_) => {}
            other => panic!("the sink got {other:?}"),
        }
    }
    says
}

/// Start one region script over the test's item whose `state_entry` asks the
/// owner for `perm_word` — an LSL permission constant's name — and whose
/// `run_time_permissions` handler says the mask it was handed, then return
/// the note channel and the frame's script thread.
///
/// This is the shape `controls_state.rs`'s end-to-end control case runs (682-724
/// to start it, 726-739 to pump and read it) on the same region-start entry the
/// production region start runs, and the source is the one the pin's own
/// permission session drives (`crates/ferroan-scripting/src/permissions.rs`
/// 414-420 and 535-536). It is here and not left to that session because the
/// session answers from its own record: this case drives the frame's registry,
/// the viewer's feed and the post the frame raises, so what it observes is the
/// region's half and not the engine's.
fn asked_script(
    frame: &TerrainFrame,
    perm_word: &str,
) -> (std::sync::mpsc::Receiver<RegionNote>, Arc<ScriptThread>) {
    let source = format!(
        "default\n{{\n    state_entry()\n    {{\n        llRequestPermissions(llGetOwner(), {perm_word});\n    }}\n    run_time_permissions(integer perm)\n    {{\n        llSay(0, \"perm \" + (string)perm);\n    }}\n}}\n"
    );
    started_script(frame, &source)
}

/// Start `source` as the test's region script over the test's item and return
/// the note channel and the frame's script thread — the plumbing
/// [`asked_script`] runs, factored out because the reset and the state change
/// below carry their own sources: each is a witness of one drive arm, and one
/// source that took a flag would make the two arms' cases read as one.
fn started_script(
    frame: &TerrainFrame,
    source: &str,
) -> (std::sync::mpsc::Receiver<RegionNote>, Arc<ScriptThread>) {
    let item = RegionScriptItem {
        item_id: item_uuid(),
        part_id: part_uuid(),
        asset_id: Uuid::nil(),
    };
    let (tx, rx) = std::sync::mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(item, source.as_bytes(), true, sink, shipped_layout())
        .expect("the frame is running")
        .blocking_wait()
        .expect("the script started");
    assert!(
        matches!(outcome, RegionScriptOutcome::Started { .. }),
        "the script did not start: {outcome:?}"
    );
    let thread = frame
        .script_thread_handle()
        .expect("the frame is running")
        .blocking_wait()
        .expect("the handle was read")
        .expect("the frame's worker started no script thread");
    (rx, thread)
}

/// Pump the script thread and collect the channel-0 says its handlers made, in
/// order — `controls_state.rs` 726-739's shape.
fn perm_says(thread: &ScriptThread, rx: &std::sync::mpsc::Receiver<RegionNote>) -> Vec<String> {
    let mut says = drain_notes(rx);
    let report = thread.set_region_clock(None).expect("the clock was set");
    assert!(!report.capped, "the pump hit a cap");
    says.extend(drain_notes(rx));
    says.iter()
        .filter(|say| say.channel == 0)
        .map(|say| String::from_utf8_lossy(&say.message).into_owned())
        .collect()
}

/// The grant end to end: a region-start script asks with its own
/// `llGetOwner()`, the question reaches the granter's viewer, the viewer says
/// yes, and the mask comes back out of the script's `run_time_permissions`
/// handler as a say. This is the row's delivery witness, and its shape is Q475's
/// end-to-end control case beside it.
///
/// What it proves that the twelve cases above cannot: those drive the frame's
/// scene-call door and the inbound answer door directly, so each proves its own
/// branch and none proves the two are joined to a running script. A frame with
/// no script thread answers `post_run_time_permissions` at its `script_clock`
/// guard and posts nothing, which is why every one of them passes without a
/// single event delivered. Here the frame has started a real script on the real
/// thread, so the post has somewhere to go and the handler has to say the mask
/// for this case to pass: a frame that wrote the grant and posted no event, that
/// posted the mask it computed rather than the one it re-read after the write,
/// or that posted to no session at all, leaves this red.
#[test]
fn a_granted_answer_reaches_the_scripts_run_time_permissions_handler() {
    // The owner is the granter, so `llGetOwner()` names a viewer that is logged
    // in. The grant is seeded the way the pin's fresh item carries it — no
    // granter and an empty mask — so both words have to change for the case to
    // pass, and the request-time revoke at 3357 does fire on it (`held.0 !=
    // agent`) and leaves it there, `EndPermissions` clearing the granter with a
    // mask that stays zero (3498-3502).
    let frame = perm_frame_owned(Uuid::nil(), 0, granter_uuid());
    let feed = rooted(&frame, granter_uuid());
    let (rx, thread) = asked_script(&frame, "PERMISSION_TAKE_CONTROLS");

    // The script's own ask reached the viewer, and nothing is granted yet.
    let questions = questions_of(&feed);
    assert_eq!(
        questions.len(),
        1,
        "the region-start script's llRequestPermissions reached the granter's viewer"
    );
    assert_eq!(questions[0].questions, PERM_TAKE, "the mask it asked for");
    assert_eq!(
        perm_grant(&frame),
        (Uuid::nil(), 0),
        "the grant is still the seeded zero before the answer"
    );

    // The viewer says yes, and the handler says the mask back.
    answer(&frame, granter_uuid(), PERM_TAKE);
    let says = perm_says(&thread, &rx);
    assert_eq!(
        says,
        vec![format!("perm {}", PERM_TAKE)],
        "run_time_permissions reached the script with the granted mask"
    );
    assert_eq!(
        perm_grant(&frame),
        (granter_uuid(), PERM_TAKE),
        "the answer wrote the granter and the mask the reader answers from"
    );
}

/// The reset's clear end to end, and the case the review's FIX turned on: the
/// drive raises it. A region script whose `run_time_permissions` handler says
/// the mask it was handed and then calls `llResetScript()` runs the drive's
/// reset arm, which raises `ferroan_scene_end_permissions()` from the script
/// thread — the D39 crossing the earlier round read as unreachable from
/// `apply_reset`'s release-hook shape and which the bridge's `end_permissions`
/// now carries as a call the frame answers on its own thread, the way the
/// listen release beside it already is.
///
/// What it proves that `a_reset_ends_the_open_question_the_grant_and_the_taken_controls`
/// cannot: that one raises `Request::PermsEnd` itself, so it witnesses the
/// frame's half and not the drive's. Here the grant is written by an answer
/// first, so the case reads `(nil, 0)` before it and `(granter, 4)` after the
/// ask and the answer, and `(nil, 0)` again once the reset has run: a drive arm
/// that raised nothing, or raised it where the frame refused, leaves that last
/// reading red.
///
/// The says are the other half. The reset re-runs the default state, whose
/// `state_entry` asks again, and neither half of the pin's end raises an event
/// — `PermsChange` (3201-3222) writes the two words and marks the item
/// persisted, and raises nothing — so a `run_time_permissions` delivered to the
/// fresh instance would say `perm 0` and the list would hold two. It has to
/// hold exactly the one say the granted answer made.
///
/// The reset is raised from a touch and not from the `run_time_permissions`
/// handler that wrote the grant, because the frame's own loop drives the script
/// thread: a handler that reset itself would run the arm inside `answer`'s
/// frames, and the grant this case reads between the two would be the one the
/// arm had already zeroed. A touch posts through
/// [`ScriptThread::region_post`], so the case chooses the moment.
#[test]
fn a_script_reset_ends_the_grant_an_answer_wrote_and_posts_no_event() {
    let frame = perm_frame_owned(Uuid::nil(), 0, granter_uuid());
    let feed = rooted(&frame, granter_uuid());
    let source = concat!(
        "default\n{\n",
        "    state_entry()\n    {\n",
        "        llRequestPermissions(llGetOwner(), PERMISSION_TAKE_CONTROLS);\n    }\n",
        "    run_time_permissions(integer perm)\n    {\n",
        "        llSay(0, \"perm \" + (string)perm);\n    }\n",
        "    touch_start(integer number)\n    {\n        llResetScript();\n    }\n",
        "}\n",
    );
    let (rx, thread) = started_script(&frame, source);

    // The script's ask reached the granter's viewer against the seeded zero.
    let questions = questions_of(&feed);
    assert_eq!(
        questions.len(),
        1,
        "the region-start script's llRequestPermissions reached the granter's viewer"
    );
    assert_eq!(
        perm_grant(&frame),
        (Uuid::nil(), 0),
        "nothing is granted yet"
    );

    // The grant is written by the answer, and stands until the reset is raised.
    answer(&frame, granter_uuid(), PERM_TAKE);
    assert_eq!(
        perm_grant(&frame),
        (granter_uuid(), PERM_TAKE),
        "the answer wrote the grant the reset has to end"
    );

    // The touch, and the drive's reset arm runs behind it.
    thread
        .region_post(item_uuid(), RegionEvent::TouchStart)
        .expect("the touch was posted");
    let says = perm_says(&thread, &rx);
    assert_eq!(
        says,
        vec![format!("perm {}", PERM_TAKE)],
        "the handler ran once and the reset posted it no event"
    );
    assert_eq!(
        perm_grant(&frame),
        (Uuid::nil(), 0),
        "the reset ended every permission, so the fresh state reads a zero grant"
    );
    // The fresh `state_entry` asked again, which is the reset having run and not
    // the end having swallowed the script.
    assert_eq!(
        questions_of(&feed).len(),
        1,
        "the fresh state's own ask opened a second question"
    );
}

/// The state change is the release the FIX does not touch, and this is the case
/// that turns a wrong call there red. The pin's `OnStateChange` (704) runs
/// `ReleaseScriptResources(ScriptEnd.StateChange)`, whose guard at 829 excludes
/// `CancelPermissionRequests` and whose caller ends nothing, so the question,
/// the grant and any registration stand; the drive's state-change arm releases
/// the listens and ends no permissions. A script that answers and is then
/// touched into asking again and changing state leaves the first answer's grant
/// and the second ask's question both in place.
///
/// The second ask and the change ride a touch and not the `run_time_permissions`
/// handler, for the reason the reset case above gives: the frame's own loop
/// drives the script thread, so a handler that changed state would run the arm
/// inside `answer`'s frames and the grant read between the two would be the one
/// the arm had already ended.
///
/// That ask carries the take bit beside the trigger bit, which is the
/// request-time revoke at 3356-3357's own condition and not a convenience: a
/// request that asks without the bit revokes it now, and with the grant's only
/// bit being the take bit that revoke would zero the grant and leave this case
/// red for a reason that has nothing to do with the state change.
#[test]
fn a_state_change_leaves_the_grant_and_the_open_question_standing() {
    let frame = perm_frame_owned(Uuid::nil(), 0, granter_uuid());
    let feed = rooted(&frame, granter_uuid());
    let source = concat!(
        "default\n{\n",
        "    state_entry()\n    {\n",
        "        llRequestPermissions(llGetOwner(), PERMISSION_TAKE_CONTROLS);\n    }\n",
        "    run_time_permissions(integer perm)\n    {\n",
        "        llSay(0, \"perm \" + (string)perm);\n    }\n",
        "    touch_start(integer number)\n    {\n",
        "        llRequestPermissions(llGetOwner(), PERMISSION_TAKE_CONTROLS | PERMISSION_TRIGGER_ANIMATION);\n",
        "        state next;\n    }\n",
        "}\n",
        "state next\n{\n    state_entry()\n    {\n        llSay(0, \"next\");\n    }\n}\n",
    );
    let (rx, thread) = started_script(&frame, source);

    assert_eq!(
        questions_of(&feed).len(),
        1,
        "the first ask reached the granter's viewer"
    );
    answer(&frame, granter_uuid(), PERM_TAKE);
    assert_eq!(
        perm_grant(&frame),
        (granter_uuid(), PERM_TAKE),
        "the answer wrote the grant before the state change"
    );

    // The touch asks again and changes state, and the drive's state-change arm
    // runs behind it.
    thread
        .region_post(item_uuid(), RegionEvent::TouchStart)
        .expect("the touch was posted");
    let says = perm_says(&thread, &rx);
    assert_eq!(
        says,
        vec![format!("perm {}", PERM_TAKE), "next".to_owned()],
        "the handler asked again and the state change ran"
    );
    assert_eq!(
        perm_grant(&frame),
        (granter_uuid(), PERM_TAKE),
        "the state change ended no permission (829's guard, 704's caller)"
    );
    let questions = questions_of(&feed);
    assert_eq!(
        questions.len(),
        1,
        "the touch's ask opened a question that outlives the state change"
    );
    assert_eq!(
        questions[0].questions,
        PERM_TAKE | PERM_TRIGGER,
        "and it is the mask the touch asked for, not the first's"
    );
}

/// The sitter cases' frame: the same stored part carrying an explicit sit
/// target one metre above its centre, identity orientation and no range
/// limit — the shape `a_sit_request_seats_the_avatar_and_answers_the_viewer`
/// seats on. The explicit branch (`HandleAgentSit` 3819-3911) writes the
/// seat without the engine branch's 10 m bound (3513), which the frame's
/// physics would fail: the logged-in avatar's actor falls while `rooted`
/// waits, and the seat the pin's sitter leg reads is the same `avatar.seat`
/// field either branch writes.
fn sitter_frame(owner: Uuid) -> TerrainFrame {
    let mut part = perm_part_owned(Uuid::nil(), 0, owner);
    part.group_position = [128.0, 128.0, 25.0];
    part.sit_target_position = [0.0, 0.0, 1.0];
    part.sit_target_rotation = [0.0, 0.0, 0.0, 1.0];
    part.sit_target_active = true;
    part.sit_active_range = 0.0;
    TerrainFrame::with_objects(
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![part],
        }]),
        None,
    )
    .expect("the frame starts")
}

/// The sitter's implicit grant, end to end: the owner sits on the test part
/// through the viewer pipeline's own `sit_request` door (Q198a), its script
/// asks for `PERMISSION_TAKE_CONTROLS`, and the request is granted without a
/// question — `GetImplicitPermissions`' sitter leg (3248-3250) answers
/// `HasSittingAvatar`, `RequestImplicitPermissions` (3266-3285) writes the
/// grant and posts the mask, and the pin returns before the question
/// (3359-3360). The seat is the same one `sitters_of_group` reads, and the
/// grant comes out of the script's own `run_time_permissions` handler, so a
/// frame that dropped the leg, granted a mask the implicit words do not
/// carry, or posted no event leaves this red.
#[test]
fn a_sitter_on_the_part_is_granted_without_a_question_and_hears_the_mask() {
    let frame = sitter_frame(granter_uuid());
    let feed = rooted(&frame, granter_uuid());
    frame
        .sit_request(granter_uuid(), part_uuid(), [0.0, 0.0, 0.0])
        .expect("the sit posts");
    wait_frames(&frame, 2);
    let (rx, thread) = asked_script(&frame, "PERMISSION_TAKE_CONTROLS");

    let questions = questions_of(&feed);
    assert!(
        questions.is_empty(),
        "the sitter's implicit grant sent no question, got {}",
        questions.len()
    );
    let says = perm_says(&thread, &rx);
    assert_eq!(
        says,
        vec![format!("perm {}", PERM_TAKE)],
        "run_time_permissions reached the script with the implicitly granted mask"
    );
    assert_eq!(
        perm_grant(&frame),
        (granter_uuid(), PERM_TAKE),
        "the implicit grant wrote the granter and the mask the reader answers from"
    );
}

/// The attachment wearer's implicit grant, end to end: the owner wears the
/// test part through the frame's test-only `admit_attachment` door onto
/// `Scene::add_attachment` — the one place Ferroan writes both halves of the
/// attach, the group-side registry `is_attachment` reads and the presence's
/// list `wearer_of` reads — and the request is granted without a question,
/// `GetImplicitPermissions`' attachment leg (3244-3247) answering
/// `IsAttachment && AttachedAvatar`. The production handlers that drive the
/// attach are P2.13c/d/e, so this is the state a worn group carries once
/// they land.
#[test]
fn an_attachments_wearer_is_granted_without_a_question_and_hears_the_mask() {
    let frame = perm_frame_owned(Uuid::nil(), 0, granter_uuid());
    let feed = rooted(&frame, granter_uuid());
    let local = frame
        .local_id_of_uuid(part_uuid())
        .expect("the stored part resolved");
    frame
        .admit_attachment(granter_uuid(), local, 4)
        .expect("the admit posts")
        .blocking_wait()
        .expect("the frame answered")
        .expect("the wearer holds a presence and the part a stored group");
    let (rx, thread) = asked_script(&frame, "PERMISSION_TAKE_CONTROLS");

    let questions = questions_of(&feed);
    assert!(
        questions.is_empty(),
        "the wearer's implicit grant sent no question, got {}",
        questions.len()
    );
    let says = perm_says(&thread, &rx);
    assert_eq!(
        says,
        vec![format!("perm {}", PERM_TAKE)],
        "run_time_permissions reached the script with the implicitly granted mask"
    );
    assert_eq!(
        perm_grant(&frame),
        (granter_uuid(), PERM_TAKE),
        "the implicit grant wrote the granter and the mask the reader answers from"
    );
}

/// The sitter's refusal, read off the pin rather than granted: a request
/// carrying a bit the sitter's implicit mask does not hold is refused by
/// `RequestImplicitPermissions`' second test (3270) and `llRequestPermissions`
/// proceeds on the false (3359-3360), so the sitter is put to the question
/// like any other avatar. The sitter's mask (3248-3250) carries no
/// `PERMISSION_ATTACH`, so the script asks for that bit and the question goes
/// out with it. This is the case that reddens a wrong implementation dropping
/// the `perm & !implicit == 0` conjunct: without it the sitter would be
/// granted the bit it cannot hold, and no question would go out.
#[test]
fn a_sitter_asking_a_bit_outside_its_implicit_mask_is_put_to_the_question() {
    let frame = sitter_frame(granter_uuid());
    let feed = rooted(&frame, granter_uuid());
    frame
        .sit_request(granter_uuid(), part_uuid(), [0.0, 0.0, 0.0])
        .expect("the sit posts");
    wait_frames(&frame, 2);
    let (rx, thread) = asked_script(&frame, "PERMISSION_ATTACH");

    let says = perm_says(&thread, &rx);
    assert!(
        says.is_empty(),
        "the refused request posts nothing until an answer, got {says:?}"
    );
    let questions = questions_of(&feed);
    assert_eq!(
        questions.len(),
        1,
        "the sitter asking a bit outside its mask is put to the question"
    );
    assert_eq!(
        questions[0].questions, PERM_ATTACH,
        "the question carries the mask the script asked for"
    );
    assert_eq!(
        questions[0].task_id,
        part_uuid(),
        "the question's task is the asking part's UUID"
    );
    assert_eq!(
        questions[0].item_id,
        item_uuid(),
        "the question's item is the asking item"
    );
    assert_eq!(
        perm_grant(&frame),
        (Uuid::nil(), 0),
        "nothing is granted while the question is open"
    );
}
