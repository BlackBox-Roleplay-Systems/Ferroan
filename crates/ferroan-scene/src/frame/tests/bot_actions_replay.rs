// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q636's (P5.47) bot chat, instant message, sit, stand and touch against the
//! pin: `fixtures/npc/bot-actions.txt`, written by `tools/npc-oracle` from the
//! pinned `BotManager.cs`, `IBotManager.cs`, `NPCModule.cs`, `INPCModule.cs` and
//! `ChatTypeEnum.cs` compiled as single files over the doubled `Scene`,
//! `ScenePresence`, `NPCAvatar` and event manager the fixture's own `doubles` row
//! names, at Pin10 `7dbaf74dd6`.
//!
//! Forty-nine scenarios in five families, and one that runs all five doors over
//! one bot. The oracle compiles the five files above from the pin and not
//! `NPCAvatar.cs`, `ScenePresence.cs` or `Scene.cs`, so a block records
//! what the *doors* decided and what they handed the module: the gate
//! (`GetBotWithPermission` 276–282 over `CheckPermissions` 451–467 and its
//! private half 482–486), the switch's three cases and the absence of a
//! `default` (1419–1447), the twelve arguments 1457–1461 passes to
//! `GridInstantMessage`, and the module's own two-stage sit and stand gate
//! (333–336, 368–371) with the four arguments 338 hands the presence. What those
//! three files do next is cited in `frame/scene_bot_actions.rs` and `npc.rs` and
//! pinned by the blocks below against Ferroan's own port.
//!
//! Four scenarios are not reproduced here, each named with its reason where it
//! sits: the three typing scenarios raise `EventManager.TriggerOnChatBroadcast`,
//! which Ferroan has no counterpart for, and `chat-other-types-have-no-case` asks
//! for `ChatTypeEnum.DebugChannel` and `.Direct`, which
//! [`crate::npc::NpcChatKind`] does not carry. All forty-nine stay in
//! [`bot_actions_fixture`]'s required list, so the fixture cannot lose a scenario
//! the row's claims name.
//!
//! The instant message is the one family where the fixture and Ferroan part
//! company on purpose. `BotManager.SendInstantMessageForBot` (1449–1467) and
//! `NPCAvatar.InstantMessage` (202–207) build the same message with two different
//! positions and two different session ids, and the row names the avatar's
//! method; `the_bot_instant_message_carries_the_bot_s_name_and_position` pins the
//! fields where the two routes differ against the avatar's cited lines, and the
//! fixture's `im0_position_zero` and `im0_session_id_nonzero` are read beside them
//! as the console route's own values.
//!
//! The sit, stand and touch counters are the doubled presence's and the doubled
//! avatar's, and the fixture's own parts are random ids no scene holds, so those
//! three families compare the gate and the arguments and leave the state to
//! `the_bot_sit_and_stand_are_the_same_seat_as_q629_s` and
//! `the_bot_touch_reads_the_part_it_names`, which sit and touch over parts that
//! exist and read what the doors left behind.

use super::*;
use crate::instant_message::{DoorError, InstantMessageDoor, OutboundMessage};

/// The ids this module's scenarios use, distinct from every other test's.
const Q636_OWNER: u128 = 0x636_0001;
const Q636_OTHER_OWNER: u128 = 0x636_0002;
const Q636_GHOST: u128 = 0x636_0003;
const Q636_TARGET: u128 = 0x636_0004;
const Q636_ABSENT: u128 = 0x636_0005;
const Q636_SEAT: u128 = 0x636_0006;
const Q636_SCRIPTED: u128 = 0x636_0007;
const Q636_ROOT: u128 = 0x636_0009;
const Q636_CHILD: u128 = 0x636_000a;
const Q636_ITEM: u128 = 0x636_0010;

/// The spy door: every message the handler sends, in order, and nothing else.
#[derive(Default)]
struct SpyDoor {
    sent: Mutex<Vec<OutboundMessage>>,
}

impl SpyDoor {
    fn taken(&self) -> Vec<OutboundMessage> {
        self.sent
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}

impl InstantMessageDoor for SpyDoor {
    fn send(&self, message: &OutboundMessage) -> Result<(), DoorError> {
        self.sent
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(message.clone());
        Ok(())
    }
}

/// A door that refuses on a bound. Nothing [`Scene::send_instant_message_for_bot`]
/// builds reaches one — the text is cut before the door runs and the bucket is
/// empty — so this is the shape of a Ferroan bound and not of the pin's, whose
/// module bounds nothing (`instant_message::DoorError::Bound`'s own note).
struct BoundDoor;

impl InstantMessageDoor for BoundDoor {
    fn send(&self, _message: &OutboundMessage) -> Result<(), DoorError> {
        Err(DoorError::Bound)
    }
}

/// The bot-actions fixture, parsed into one row map per scenario, as
/// [`say_fixture`] reads the say one's.
fn bot_actions_fixture() -> HashMap<String, HashMap<String, String>> {
    let table = include_str!("../../../../../fixtures/npc/bot-actions.txt");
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
        "chat-say-owner",
        "chat-whisper-owner",
        "chat-shout-owner",
        "chat-negative-channel",
        "chat-text-verbatim",
        "chat-text-non-ascii",
        "chat-empty-text",
        "chat-stranger",
        "chat-nil-caller",
        "chat-self-caller",
        "chat-unknown-bot",
        "chat-after-remove",
        "chat-broadcast-has-no-case",
        "chat-other-types-have-no-case",
        "chat-typing-start",
        "chat-typing-stop",
        "chat-typing-without-presence",
        "chat-owner-per-bot",
        "im-owner",
        "im-target-absent",
        "im-target-nil",
        "im-two-orders",
        "im-text-non-ascii",
        "im-stranger",
        "im-nil-caller",
        "im-unknown-bot",
        "im-after-remove",
        "im-name-empty-without-presence",
        "sit-owner",
        "sit-part-is-not-looked-up",
        "sit-without-presence",
        "sit-stranger",
        "sit-unknown-bot",
        "sit-after-remove",
        "stand-owner",
        "stand-after-sit",
        "stand-without-presence",
        "stand-stranger",
        "stand-unknown-bot",
        "stand-after-remove",
        "touch-owner",
        "touch-answer-is-the-avatar-answer",
        "touch-without-presence",
        "touch-stranger",
        "touch-nil-caller",
        "touch-unknown-bot",
        "touch-after-remove",
        "touch-module-unknown-agent",
        "all-five-over-one-bot",
    ] {
        assert!(rows.contains_key(required), "the fixture lost {required}");
    }
    rows
}

// ── the five doors, over `answer`, as [`npc_sit`] and [`npc_chat`] read theirs ──

/// `BotManager.BotChat` (1411–1447) through the frame's own dispatch arm.
fn bot_chat_door(
    scene: &mut Scene,
    bot: Uuid,
    channel: i32,
    kind: crate::npc::NpcChatKind,
    text: &str,
    owner: Uuid,
) -> crate::npc::BotChatVerdict {
    let (reply, done) = pending();
    assert!(answer(
        Request::BotChat {
            bot,
            channel,
            kind,
            text: text.to_owned(),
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

/// `BotManager.SendInstantMessageForBot` (1449–1467) through the dispatch arm.
/// The text is passed as the door would have cut it; the cut itself is
/// [`TerrainFrame::send_instant_message_for_bot`]'s and is pinned by
/// `the_instant_message_door_cuts_its_text_on_a_character_border`.
fn im_door(
    scene: &mut Scene,
    bot: Uuid,
    target: Uuid,
    text: &str,
    owner: Uuid,
) -> crate::npc::NpcInstantMessageVerdict {
    let (reply, done) = pending();
    assert!(answer(
        Request::SendInstantMessageForBot {
            bot,
            target,
            text: text.to_owned(),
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

/// `BotManager.SitBotOnObject` (1470–1477) through the dispatch arm.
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

/// `BotManager.StandBotUp` (1479–1486) through the dispatch arm.
fn stand_bot_door(scene: &mut Scene, bot: Uuid, owner: Uuid) -> bool {
    let (reply, done) = pending();
    assert!(answer(
        Request::StandBotUp { bot, owner, reply },
        scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    done.blocking_wait().unwrap()
}

/// `BotManager.BotTouchObject` (1488–1493) through the dispatch arm.
fn touch_bot_door(
    scene: &mut Scene,
    bot: Uuid,
    object: Uuid,
    owner: Uuid,
) -> crate::npc::NpcTouchVerdict {
    let (reply, done) = pending();
    assert!(answer(
        Request::BotTouchObject {
            bot,
            object,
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

/// Install the door the instant message is handed to, as
/// [`TerrainFrame::set_instant_message_door`] posts it. `None` is the region's
/// stock state and `InstantMessageModule.OnInstantMessage`'s null guard
/// (143–144).
fn install_im_door(scene: &mut Scene, door: Option<Arc<dyn InstantMessageDoor>>) {
    let (reply, done) = pending();
    assert!(answer(
        Request::InstantMessageDoor { door, reply },
        scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    done.blocking_wait().unwrap();
}

// ── the rig ───────────────────────────────────────────────────────────────────

/// A bare scene with an owner seated and one bot created for it, the shape
/// `BotActionsScene` (`Program.cs`) builds: the `owner-look` seat, `Probe Bot` at
/// the position [`bot_input`] carries, and the record `create_bot` stores.
fn actions_scene() -> (Scene, Uuid, Uuid) {
    let mut scene = bare_scene();
    let owner = Uuid::from_u128(Q636_OWNER);
    seat_owner(&mut scene, owner, 1);
    let bot = create_bot(&mut scene, bot_input(owner, Uuid::nil(), "", true)).expect("the bot");
    (scene, owner, bot)
}

/// The part fields a touch or a sit test sets, over `blank_part`'s zeros.
struct ActionPart {
    position: [f32; 3],
    offset: [f32; 3],
    scripted: bool,
    seat: Option<([f32; 3], [f32; 4])>,
}

impl ActionPart {
    /// An unscripted part at `position`, with no sit target and a zero offset.
    fn new(position: [f32; 3]) -> ActionPart {
        ActionPart {
            position,
            offset: [0.0; 3],
            scripted: false,
            seat: None,
        }
    }

    /// The same part holding one LSL row, which is what
    /// [`crate::npc::touchable`] reads as the part's own mask test.
    fn scripted(mut self) -> ActionPart {
        self.scripted = true;
        self
    }

    /// The same part carrying a sit target at `target`, turned by `rotation` and
    /// reachable four metres out.
    fn sitting(mut self, target: [f32; 3], rotation: [f32; 4]) -> ActionPart {
        self.seat = Some((target, rotation));
        self
    }

    /// The same part with `offset` as its `OffsetPosition`, which the grab
    /// negates (`NPCAvatar.cs` 186).
    fn offset(mut self, offset: [f32; 3]) -> ActionPart {
        self.offset = offset;
        self
    }
}

/// One rezzed part carrying `spec`, inserted into the runtime layer the way
/// [`sit_part`] inserts one, and answered by its uuid.
fn rezz(scene: &mut Scene, uuid: u128, local_id: u32, spec: &ActionPart) -> Uuid {
    let id = Uuid::from_u128(uuid);
    let mut part = crate::xml::blank_part();
    part.uuid = id;
    part.local_id = local_id;
    part.group_position = spec.position;
    part.offset = spec.offset;
    if let Some((target, rotation)) = spec.seat {
        part.sit_target_position = target;
        part.sit_target_rotation = rotation;
        part.sit_target_active = target != [0.0; 3] || rotation != [0.0, 0.0, 0.0, 1.0];
        part.sit_active_range = 4.0;
    }
    if spec.scripted {
        // The row the pin's fan-out walk posts to (`PhloxEngine.cs`
        // 2036–2044): a script item is an inventory row of `AssetType.LSLText`,
        // and `StoredScene::lsl_item_ids` filters on that figure and not on the
        // inventory type, so a row carrying only `INV_TYPE_LSL` is not a script.
        let mut row = crate::xml::blank_item(1);
        row.item_id = Uuid::from_u128(Q636_ITEM + local_id as u128);
        row.parent_part_id = id;
        row.inv_type = INV_TYPE_LSL;
        row.asset_type = ASSET_TYPE_LSL_TEXT;
        row.running = true;
        part.items.push(row);
    }
    let linkset = LinksetPermissions::from_parts(&part, &[]);
    let update = StoredPrimUpdate::from_rez(&part, &linkset, local_id, false);
    let flags = crate::stored_scene::rezzed_update_flags(&part);
    scene.objects.insert_runtime(part, update, flags, false);
    id
}

/// Link two rezzed parts into one group, root first. `StoredScene::describe`'s
/// runtime branch reads the root from `link_of` (`stored_scene.rs` 3418), so a
/// solo runtime prim is its own root and the touchability test's second step
/// (`NPCAvatar.cs` 175–176) needs the link to exist before it can be read.
fn link_pair(scene: &mut Scene, root: u32, child: u32) {
    let member = |id: u32| {
        let view = scene.objects.view(id).expect("the live view");
        LinkMember {
            part: (*view.part).clone(),
            update: Arc::clone(&view.update),
            flags: FULL_UPDATE,
        }
    };
    assert!(
        scene
            .objects
            .commit_link(vec![member(root), member(child)], (Uuid::nil(), None))
    );
}

/// The four flags `AppendBotActionVerdicts` (`Program.cs`) records for every
/// scenario, read off the scene the door was driven over. `asked` is the id the
/// order named, which is not the bot's in the two unknown-id scenarios.
///
/// `record_present` and `is_bot` are the pin's two reads of one dictionary
/// (`GetBot` 267–274 and `IsBot` 576–580) and Ferroan has one answer for both;
/// saying so is the point, since a gate keyed on the NPC record alone would pass
/// a stranger scenario and fail these.
fn check_gate_flags(
    rows: &HashMap<String, HashMap<String, String>>,
    scenario: &str,
    scene: &mut Scene,
    asked: Uuid,
) {
    let flag = |scenario: &str, key: &str| fixture_flag(rows, scenario, key);
    let record = bot_state(scene, asked).is_some();
    assert_eq!(
        flag(scenario, "record_present"),
        record,
        "{scenario}: record_present"
    );
    assert_eq!(flag(scenario, "is_bot"), record, "{scenario}: is_bot");
    assert_eq!(
        flag(scenario, "module_record_present"),
        scene.npcs.contains_key(&asked),
        "{scenario}: module_record_present"
    );
    assert_eq!(
        flag(scenario, "presence_present"),
        scene.presences.contains_key(&asked),
        "{scenario}: presence_present"
    );
}

/// The line a bot-chat door raised, if it raised one. The door's
/// [`crate::npc::BotChatVerdict`] wraps the module's
/// [`crate::npc::NpcChatVerdict`] and Q630's [`say_answer`] reads the inner one,
/// so a refusal at the gate, at the bound or at the switch answers `None` and
/// the two are not confused with a line that carries no text.
fn bot_chat_line(verdict: &crate::npc::BotChatVerdict) -> Option<crate::npc::NpcChat> {
    match verdict {
        crate::npc::BotChatVerdict::Chat(inner) => say_answer(inner).1,
        crate::npc::BotChatVerdict::Gate
        | crate::npc::BotChatVerdict::PastBound
        | crate::npc::BotChatVerdict::NoCase => None,
    }
}

/// One recorded chat call against the line Ferroan raised, each key its own
/// assertion, as Q630's `check_calls` reads the say fixture's.
///
/// The fixture's `chat_calls` counts the calls the pinned module handed the
/// avatar (`NPCModule.cs` 305, 320, 355), which is one for every id the module's
/// dictionary holds — `chat-empty-text` included, where the avatar's own drop at
/// 261–262 is not compiled here and Ferroan raises
/// [`crate::npc::NpcChatRaised::EmptyChannelZero`] instead. So the count reads
/// the verdict's shape, and the line's own keys are compared only where Ferroan
/// raised one.
fn check_chat_calls(
    rows: &HashMap<String, HashMap<String, String>>,
    scenario: &str,
    verdict: &crate::npc::BotChatVerdict,
    input: &str,
) {
    let text = |scenario: &str, key: &str| fixture_text(rows, scenario, key);
    let number = |scenario: &str, key: &str| fixture_number(rows, scenario, key);
    let called = matches!(
        verdict,
        crate::npc::BotChatVerdict::Chat(crate::npc::NpcChatVerdict::Raised(_))
    );
    assert_eq!(
        number(scenario, "chat_calls"),
        i64::from(called),
        "{scenario}: chat_calls"
    );
    let Some(line) = bot_chat_line(verdict) else {
        return;
    };
    assert_eq!(
        number(scenario, "chat0_channel"),
        i64::from(line.channel),
        "{scenario}: chat0_channel"
    );
    assert_eq!(
        text(scenario, "chat0_kind"),
        format!("{:?}", line.kind),
        "{scenario}: chat0_kind"
    );
    let trimmed = input.trim();
    let untrimmed = input != trimmed;
    // The fixture's text is the module's pass-through (305): the input when a
    // trim is owed and the line's text when it is not, the two halves Q630's
    // `check_calls` compares so that a port trimming at the module, or never
    // trimming at all, fails.
    assert_eq!(
        text(scenario, "chat0_text"),
        if untrimmed {
            input
        } else {
            line.message.as_str()
        },
        "{scenario}: chat0_text"
    );
    assert_eq!(
        number(scenario, "chat0_text_bytes"),
        i64::try_from(if untrimmed {
            input.len()
        } else {
            line.message.len()
        })
        .expect("the length fits"),
        "{scenario}: chat0_text_bytes"
    );
    if untrimmed {
        assert_eq!(
            line.message, trimmed,
            "{scenario}: the line carries the trimmed text"
        );
        assert!(
            line.message.len() < input.len(),
            "{scenario}: the trim removed the padding"
        );
    }
    // The name and the position the line carries are the record's and the
    // presence's, which the fixture records for the chat family only as the
    // counters above; `the_chat_line_carries_the_bot_s_name_and_position` reads
    // them off the line itself.
}

/// The five counters a chat order leaves alone, and the four the instant message,
/// the sit, the stand and the touch each move in their own family.
fn check_chat_leaves_the_others_alone(
    rows: &HashMap<String, HashMap<String, String>>,
    scenario: &str,
) {
    let number = |scenario: &str, key: &str| fixture_number(rows, scenario, key);
    for key in [
        "broadcast_calls",
        "im_calls",
        "sit_calls",
        "stand_calls",
        "touch_calls",
    ] {
        assert_eq!(number(scenario, key), 0, "{scenario}: {key}");
    }
}

// ── the comparison ────────────────────────────────────────────────────────────

/// Q636: the bot-actions fixture, compared. The oracle compiles the pinned
/// `BotManager.cs` and `NPCModule.cs` as single files over the doubled scene its
/// own `doubles` row names, so it records what the five doors decided: the gate
/// (276–282, over 451–467 and 482–486), the switch's three cases and the absence
/// of a `default` (1419–1447), the twelve arguments 1457–1461 passes, and the
/// module's two-stage sit and stand gate (333–336, 368–371).
///
/// Keys with no Ferroan counterpart are skipped where they sit, with the reason.
/// The whole family is worth reading together: the gate is repeated per door on
/// purpose (`Program.cs`'s own note), and a port that lifted the gate into one
/// helper and dropped it from the touch would pass a shared gate test and fail
/// its own.
#[test]
fn bot_actions_match_the_bot_actions_oracle() {
    let rows = bot_actions_fixture();
    let flag = |s: &str, k: &str| fixture_flag(&rows, s, k);
    let text = |s: &str, k: &str| fixture_text(&rows, s, k);
    let number = |s: &str, k: &str| fixture_number(&rows, s, k);
    // The oracle's scenario position (`BotActionsScene` → `CreateOne`) and the
    // name its create stores, which is what the message and the line carry.
    let start = [128.0, 128.0, 25.0];

    // --- chat: the three cases (1421–1429) ----------------------------------

    for (scenario, kind, channel, say) in [
        (
            "chat-say-owner",
            crate::npc::NpcChatKind::Say,
            0i32,
            "hello",
        ),
        (
            "chat-whisper-owner",
            crate::npc::NpcChatKind::Whisper,
            3,
            "quiet",
        ),
        (
            "chat-shout-owner",
            crate::npc::NpcChatKind::Shout,
            7,
            "loud",
        ),
        (
            "chat-negative-channel",
            crate::npc::NpcChatKind::Say,
            -3,
            "hello",
        ),
        (
            "chat-text-non-ascii",
            crate::npc::NpcChatKind::Say,
            0,
            "café ✓ — ü",
        ),
    ] {
        let (mut scene, owner, bot) = actions_scene();
        let verdict = bot_chat_door(&mut scene, bot, channel, kind, say, owner);
        check_gate_flags(&rows, scenario, &mut scene, bot);
        check_chat_calls(&rows, scenario, &verdict, say);
        check_chat_leaves_the_others_alone(&rows, scenario);
        assert!(
            matches!(
                verdict,
                crate::npc::BotChatVerdict::Chat(crate::npc::NpcChatVerdict::Raised(
                    crate::npc::NpcChatRaised::Line(_)
                ))
            ),
            "{scenario}: the case ran and raised a line"
        );
        let crate::npc::BotChatVerdict::Chat(crate::npc::NpcChatVerdict::Raised(
            crate::npc::NpcChatRaised::Line(line),
        )) = verdict
        else {
            unreachable!("asserted above")
        };
        assert_eq!(line.name, "Probe Bot", "{scenario}: the line's name");
        assert_eq!(line.agent, bot, "{scenario}: the line's sender");
        close3(
            &format!("{scenario}: the line's position"),
            line.position,
            start,
        );
    }

    // `chat-text-verbatim` is the trim evidence from the fixture's side: the
    // module passes the text whole (305), so the padding recorded here is what
    // Ferroan's line must then lose (`NPCAvatar.cs` 260, cited and not compiled).
    {
        let scenario = "chat-text-verbatim";
        let (mut scene, owner, bot) = actions_scene();
        let input = "  hello   world  ";
        let verdict = bot_chat_door(
            &mut scene,
            bot,
            0,
            crate::npc::NpcChatKind::Say,
            input,
            owner,
        );
        check_gate_flags(&rows, scenario, &mut scene, bot);
        check_chat_calls(&rows, scenario, &verdict, input);
        check_chat_leaves_the_others_alone(&rows, scenario);
        assert_eq!(text(scenario, "chat0_text"), input, "{scenario}");
        assert_eq!(number(scenario, "chat0_text_bytes"), 17, "{scenario}");
    }

    // `chat-empty-text` is the channel-0 drop, and the one scenario in this
    // family where the fixture and Ferroan disagree by design: the module answers
    // true and calls the avatar (303–307), and the avatar's own drop at 261–262
    // is not compiled here. Ferroan raises `EmptyChannelZero` and carries no
    // line, so the count still reads one and the text keys are the fixture's.
    {
        let scenario = "chat-empty-text";
        let (mut scene, owner, bot) = actions_scene();
        let verdict = bot_chat_door(&mut scene, bot, 0, crate::npc::NpcChatKind::Say, "", owner);
        check_gate_flags(&rows, scenario, &mut scene, bot);
        assert!(
            matches!(
                verdict,
                crate::npc::BotChatVerdict::Chat(crate::npc::NpcChatVerdict::Raised(
                    crate::npc::NpcChatRaised::EmptyChannelZero
                ))
            ),
            "{scenario}: the channel-0 drop"
        );
        assert_eq!(number(scenario, "chat_calls"), 1, "{scenario}: chat_calls");
        assert_eq!(text(scenario, "chat0_text"), "", "{scenario}: chat0_text");
        assert_eq!(number(scenario, "chat0_text_bytes"), 0, "{scenario}");
        assert_eq!(number(scenario, "chat0_channel"), 0, "{scenario}");
        assert_eq!(text(scenario, "chat0_kind"), "Say", "{scenario}");
        check_chat_leaves_the_others_alone(&rows, scenario);
    }

    // The gate's two admissions, and the stranger's refusal below. `CheckPermissions`
    // (451–467) tests the module's dictionary first and answers true when the
    // caller is the bot itself (458–459); otherwise the private half (482–486)
    // admits a zero caller, an unowned bot, the owner, or the bot's own id again.
    // A nil caller therefore passes without being the owner, and the bot ordering
    // itself passes without any of the four clauses' owner test.
    for scenario in ["chat-nil-caller", "chat-self-caller"] {
        let (mut scene, _owner, bot) = actions_scene();
        // The self caller is the bot's own id, which the create draws and this
        // test does not choose, so it is read back rather than fixed.
        let caller = if scenario == "chat-self-caller" {
            bot
        } else {
            Uuid::nil()
        };
        let verdict = bot_chat_door(
            &mut scene,
            bot,
            0,
            crate::npc::NpcChatKind::Say,
            "hello",
            caller,
        );
        check_gate_flags(&rows, scenario, &mut scene, bot);
        check_chat_calls(&rows, scenario, &verdict, "hello");
        check_chat_leaves_the_others_alone(&rows, scenario);
    }
    {
        let scenario = "chat-stranger";
        let (mut scene, _owner, bot) = actions_scene();
        let stranger = Uuid::from_u128(Q636_ABSENT);
        let verdict = bot_chat_door(
            &mut scene,
            bot,
            0,
            crate::npc::NpcChatKind::Say,
            "hello",
            stranger,
        );
        check_gate_flags(&rows, scenario, &mut scene, bot);
        assert!(
            matches!(verdict, crate::npc::BotChatVerdict::Gate),
            "{scenario}: a stranger is refused at the gate"
        );
        assert_eq!(number(scenario, "chat_calls"), 0, "{scenario}: chat_calls");
        assert!(
            flag(scenario, "caller_is_not_the_owner"),
            "{scenario}: the premise"
        );
        check_chat_leaves_the_others_alone(&rows, scenario);
    }

    // An id the session never held, and the bot removed between the order and
    // the frame. Both stop at the gate (279) with all four flags false, and the
    // second is the brief's "bot removed between order and frame".
    for (scenario, removed) in [("chat-unknown-bot", false), ("chat-after-remove", true)] {
        let (mut scene, owner, bot) = actions_scene();
        if removed {
            assert!(remove_bot(&mut scene, bot, owner), "{scenario}: the remove");
        }
        let asked = if removed {
            bot
        } else {
            Uuid::from_u128(Q636_GHOST)
        };
        let verdict = bot_chat_door(
            &mut scene,
            asked,
            0,
            crate::npc::NpcChatKind::Say,
            "hello",
            owner,
        );
        check_gate_flags(&rows, scenario, &mut scene, asked);
        assert!(
            matches!(verdict, crate::npc::BotChatVerdict::Gate),
            "{scenario}: the gate refuses"
        );
        assert_eq!(number(scenario, "chat_calls"), 0, "{scenario}: chat_calls");
        check_chat_leaves_the_others_alone(&rows, scenario);
    }

    // `ChatTypeEnum.Broadcast` (255) has no case in the switch (1419–1446), which
    // has no `default` either: the order runs, the gate passes and nothing is
    // said. The broadcast route the avatar owns (`NPCAvatar.cs` 158–161) is not
    // reached from this door, and Q630's `npc_broadcast` is that method and not
    // this one.
    {
        let scenario = "chat-broadcast-has-no-case";
        let (mut scene, owner, bot) = actions_scene();
        let verdict = bot_chat_door(
            &mut scene,
            bot,
            0,
            crate::npc::NpcChatKind::Broadcast,
            "hello",
            owner,
        );
        check_gate_flags(&rows, scenario, &mut scene, bot);
        assert_eq!(
            verdict,
            crate::npc::BotChatVerdict::NoCase,
            "{scenario}: the switch has no case for it"
        );
        assert_eq!(number(scenario, "chat_calls"), 0, "{scenario}: chat_calls");
        check_chat_leaves_the_others_alone(&rows, scenario);
    }

    // `chat-other-types-have-no-case` asks for `ChatTypeEnum.DebugChannel` (6)
    // and `.Direct` (9), which are neither of the four cases and neither of the
    // four variants [`crate::npc::NpcChatKind`] carries, so there is no value to
    // hand this door. The absence they record is the one above reproduces.
    assert_eq!(
        number("chat-other-types-have-no-case", "chat_calls"),
        0,
        "chat-other-types-have-no-case: nothing is said"
    );
    assert!(
        flag("chat-other-types-have-no-case", "presence_present"),
        "chat-other-types-have-no-case: the gate passed and the switch said nothing"
    );
    assert!(
        flag("chat-other-types-have-no-case", "record_present"),
        "chat-other-types-have-no-case: the record was there to read"
    );

    // `chat-typing-start`, `chat-typing-stop` and
    // `chat-typing-without-presence` are the typing branch (1430–1445), the one
    // branch of the switch that never reaches `NPCModule`: it builds an
    // `OSChatMessage` with the bot's own uuid (1438) and its name (1439), takes
    // the presence's pose as the position when there is one (1441–1443), and
    // raises `EventManager.TriggerOnChatBroadcast` with a null presence (1444).
    // The type figure is `ChatTypeEnum` 4 or 5 and the channel and the text are
    // the order's own, passed through unchanged. Ferroan has no counterpart for
    // that trigger, and [`crate::npc::NpcChatKind`] carries no typing variant, so
    // the door cannot be asked for it and the three blocks are not reproduced.
    // They stay in [`bot_actions_fixture`]'s required list, and what they record is
    // read here as the reason they are not ported: the type figures the door has
    // no variant for, and the null-presence case where the name comes back empty
    // (587) and the position comes back zero because 1442–1443 is skipped.
    for (scenario, kind, say) in [
        ("chat-typing-start", 4i64, "typing"),
        ("chat-typing-stop", 5, "done"),
        ("chat-typing-without-presence", 4, "typing"),
    ] {
        assert_eq!(number(scenario, "chat_calls"), 0, "{scenario}: chat_calls");
        assert_eq!(number(scenario, "broadcast_calls"), 1, "{scenario}");
        assert_eq!(number(scenario, "broadcast0_type"), kind, "{scenario}");
        assert_eq!(
            text(scenario, "broadcast0_channel"),
            "2",
            "{scenario}: the order's own channel, passed through (1435)"
        );
        assert_eq!(
            text(scenario, "broadcast0_message"),
            say,
            "{scenario}: the order's own text, passed through (1436)"
        );
        assert!(
            flag(scenario, "broadcast0_sender_null"),
            "{scenario}: 1444 passes a null presence"
        );
        assert!(
            flag(scenario, "broadcast0_sender_uuid_matches_bot"),
            "{scenario}: and the bot's own uuid at 1438"
        );
    }
    assert!(
        !flag("chat-typing-without-presence", "presence_present"),
        "chat-typing-without-presence: the presence is gone"
    );
    assert!(
        flag("chat-typing-without-presence", "broadcast0_from_is_empty"),
        "chat-typing-without-presence: GetBotName answers empty (587)"
    );
    assert!(
        flag("chat-typing-without-presence", "broadcast0_position_zero"),
        "chat-typing-without-presence: the pose is read from no presence"
    );
    for scenario in ["chat-typing-start", "chat-typing-stop"] {
        assert!(
            flag(scenario, "broadcast0_from_matches_presence_name"),
            "{scenario}: and the name is the presence's"
        );
        assert!(
            flag(scenario, "broadcast0_position_is_the_presence_pose"),
            "{scenario}: and the position is the presence's pose, not zero"
        );
    }

    // Two bots, two owners, one session: each order is admitted for its own
    // owner's bot. The fixture records the two admitted lines and no gate flags,
    // so the two crossed orders below are extra evidence and not a comparison —
    // they are what separates the per-bot gate (276–282, which reads the record
    // the order named) from a session-wide one.
    {
        let scenario = "chat-owner-per-bot";
        let mut scene = bare_scene();
        let owner = Uuid::from_u128(Q636_OWNER);
        let other = Uuid::from_u128(Q636_OTHER_OWNER);
        seat_owner(&mut scene, owner, 1);
        seat_owner(&mut scene, other, 2);
        let first =
            create_bot(&mut scene, bot_input(owner, Uuid::nil(), "", true)).expect("the first");
        let second =
            create_bot(&mut scene, bot_input(other, Uuid::nil(), "", true)).expect("the second");
        let first_line = bot_chat_line(&bot_chat_door(
            &mut scene,
            first,
            0,
            crate::npc::NpcChatKind::Say,
            "mine",
            owner,
        ))
        .expect("the first owner's own bot raises a line");
        assert_eq!(first_line.message, "mine", "{scenario}: the first line");
        assert_eq!(
            first_line.name, "Probe Bot",
            "{scenario}: the first line's name"
        );
        assert!(
            matches!(
                bot_chat_door(
                    &mut scene,
                    first,
                    0,
                    crate::npc::NpcChatKind::Say,
                    "crossed",
                    other
                ),
                crate::npc::BotChatVerdict::Gate
            ),
            "{scenario}: the first bot is refused for the second's owner"
        );
        assert!(
            matches!(
                bot_chat_door(
                    &mut scene,
                    second,
                    0,
                    crate::npc::NpcChatKind::Say,
                    "crossed",
                    owner
                ),
                crate::npc::BotChatVerdict::Gate
            ),
            "{scenario}: the second bot is refused for the first's owner"
        );
        let second_line = bot_chat_line(&bot_chat_door(
            &mut scene,
            second,
            0,
            crate::npc::NpcChatKind::Say,
            "theirs",
            other,
        ))
        .expect("the second owner's own bot raises a line");
        assert_eq!(second_line.message, "theirs", "{scenario}: the second line");
        assert_ne!(first, second, "{scenario}: two bots");
        assert_eq!(
            number(scenario, "first_chats"),
            1,
            "{scenario}: first_chats"
        );
        assert_eq!(
            number(scenario, "second_chats"),
            1,
            "{scenario}: second_chats"
        );
        assert_eq!(
            text(scenario, "first_text"),
            "mine",
            "{scenario}: first_text"
        );
        assert_eq!(
            text(scenario, "second_text"),
            "theirs",
            "{scenario}: second_text"
        );
        assert!(
            flag(scenario, "first_owner_is_the_first"),
            "{scenario}: first_owner_is_the_first"
        );
        assert!(
            flag(scenario, "second_owner_is_the_second"),
            "{scenario}: second_owner_is_the_second"
        );
        assert_eq!(number(scenario, "bots_recorded"), 2, "{scenario}");
        // The owner the record stores is the one the gate reads, so the two
        // crossed refusals above are the record's and not the seat's.
        assert_eq!(
            bot_state(&mut scene, first).expect("the record").owner,
            owner
        );
        assert_eq!(
            bot_state(&mut scene, second).expect("the record").owner,
            other
        );
    }

    // --- instant message: SendInstantMessageForBot 1449–1467 -----------------

    // The twelve arguments 1457–1461 passes and the trigger at 1463, over a door
    // installed so the message has somewhere to go. `im0_position_zero` and
    // `im0_session_id_nonzero` are the console route's `Vector3.Zero` and
    // `UUID.Random()`; Ferroan follows `NPCAvatar.InstantMessage` (202–207),
    // which sends the bot's position and a zero session, and
    // `the_bot_instant_message_carries_the_bot_s_name_and_position` pins the
    // three fields those two keys witness.
    for (scenario, target, note) in [
        ("im-owner", Uuid::from_u128(Q636_TARGET), ""),
        ("im-target-absent", Uuid::from_u128(Q636_ABSENT), "absent"),
        ("im-target-nil", Uuid::nil(), "nil"),
    ] {
        let (mut scene, owner, bot) = actions_scene();
        let door = Arc::new(SpyDoor::default());
        install_im_door(
            &mut scene,
            Some(Arc::clone(&door) as Arc<dyn InstantMessageDoor>),
        );
        let verdict = im_door(&mut scene, bot, target, "hello", owner);
        check_gate_flags(&rows, scenario, &mut scene, bot);
        assert_eq!(
            verdict,
            crate::npc::NpcInstantMessageVerdict::Sent,
            "{scenario}"
        );
        let sent = door.taken();
        assert_eq!(number(scenario, "im_calls"), 1, "{scenario}: im_calls");
        assert_eq!(sent.len(), 1, "{scenario}: one message");
        let message = &sent[0];
        assert_eq!(message.from_agent_id, bot, "{scenario}: from_agent_id");
        assert!(flag(scenario, "im0_from_agent_matches_bot"), "{scenario}");
        assert_eq!(
            message.from_agent_name, "Probe Bot",
            "{scenario}: from_agent_name"
        );
        assert_eq!(
            text(scenario, "im0_from_agent_name"),
            "Probe Bot",
            "{scenario}"
        );
        assert_eq!(message.to_agent_id, target, "{scenario}: to_agent_id");
        assert_eq!(
            flag(scenario, "im0_to_agent_matches_target"),
            message.to_agent_id == target,
            "{scenario}: im0_to_agent_matches_target"
        );
        assert_eq!(
            message.dialog,
            crate::instant_message::DIALOG_MESSAGE_FROM_AGENT,
            "{scenario}: dialog"
        );
        assert_eq!(number(scenario, "im0_dialog"), 0, "{scenario}: im0_dialog");
        assert!(
            flag(scenario, "im0_dialog_is_message_from_agent"),
            "{scenario}: MessageFromAgent is the byte the module passes"
        );
        assert!(!message.from_group, "{scenario}: from_group");
        assert_eq!(message.message, "hello", "{scenario}: message");
        assert_eq!(text(scenario, "im0_message"), "hello", "{scenario}");
        assert_eq!(message.offline, 0, "{scenario}: offline");
        assert!(message.binary_bucket.is_empty(), "{scenario}: the bucket");
        assert_eq!(number(scenario, "im0_bucket_bytes"), 0, "{scenario}");
        check_chat_leaves_the_others_alone_but_im(&rows, scenario);
        if note == "absent" {
            assert!(
                flag(scenario, "target_has_no_presence"),
                "{scenario}: the target is in no region"
            );
            assert!(
                !scene.presences.contains_key(&target),
                "{scenario}: Ferroan holds no presence for it either"
            );
        }
    }

    // Two orders, two messages: the ids, the name and the dialog do not move and
    // the texts do. `im_session_ids_distinct` is the console route's
    // `UUID.Random()` drawn twice (1460); Ferroan sends the avatar's zero
    // session, so the two are equal and the key is read beside that.
    {
        let scenario = "im-two-orders";
        let (mut scene, owner, bot) = actions_scene();
        let door = Arc::new(SpyDoor::default());
        install_im_door(
            &mut scene,
            Some(Arc::clone(&door) as Arc<dyn InstantMessageDoor>),
        );
        let target = Uuid::from_u128(Q636_TARGET);
        assert_eq!(
            im_door(&mut scene, bot, target, "first", owner),
            crate::npc::NpcInstantMessageVerdict::Sent,
            "{scenario}"
        );
        assert_eq!(
            im_door(&mut scene, bot, target, "second", owner),
            crate::npc::NpcInstantMessageVerdict::Sent,
            "{scenario}"
        );
        check_gate_flags(&rows, scenario, &mut scene, bot);
        let sent = door.taken();
        assert_eq!(number(scenario, "im_calls"), 2, "{scenario}: im_calls");
        assert_eq!(sent.len(), 2, "{scenario}: two messages");
        assert_eq!(sent[0].message, "first", "{scenario}: im0");
        assert_eq!(sent[1].message, "second", "{scenario}: im1");
        assert!(flag(scenario, "im0_message_differs"), "{scenario}");
        assert!(flag(scenario, "im_names_agree"), "{scenario}");
        assert_eq!(
            sent[0].from_agent_name, sent[1].from_agent_name,
            "{scenario}"
        );
        assert_eq!(sent[0].im_session_id, sent[1].im_session_id, "{scenario}");
        assert_eq!(
            sent[0].im_session_id,
            Uuid::nil(),
            "{scenario}: the avatar's zero session"
        );
        assert!(
            flag(scenario, "im_session_ids_distinct"),
            "{scenario}: the console route draws one per order"
        );
    }

    // The text reaches the message whole, escapes and all.
    {
        let scenario = "im-text-non-ascii";
        let (mut scene, owner, bot) = actions_scene();
        let door = Arc::new(SpyDoor::default());
        install_im_door(
            &mut scene,
            Some(Arc::clone(&door) as Arc<dyn InstantMessageDoor>),
        );
        let verdict = im_door(
            &mut scene,
            bot,
            Uuid::from_u128(Q636_TARGET),
            "café ✓ — ü",
            owner,
        );
        check_gate_flags(&rows, scenario, &mut scene, bot);
        assert_eq!(
            verdict,
            crate::npc::NpcInstantMessageVerdict::Sent,
            "{scenario}"
        );
        let sent = door.taken();
        assert_eq!(sent[0].message, "café ✓ — ü", "{scenario}: the message");
        assert_eq!(
            text(scenario, "im0_message"),
            "café ✓ — ü",
            "{scenario}: the fixture's text"
        );
    }

    // The gate's refusals and admissions, as the chat family's.
    for (scenario, caller, admitted) in [
        ("im-stranger", Uuid::from_u128(Q636_ABSENT), false),
        ("im-nil-caller", Uuid::nil(), true),
    ] {
        let (mut scene, _owner, bot) = actions_scene();
        let door = Arc::new(SpyDoor::default());
        install_im_door(
            &mut scene,
            Some(Arc::clone(&door) as Arc<dyn InstantMessageDoor>),
        );
        let verdict = im_door(
            &mut scene,
            bot,
            Uuid::from_u128(Q636_TARGET),
            "hello",
            caller,
        );
        check_gate_flags(&rows, scenario, &mut scene, bot);
        assert_eq!(
            verdict,
            if admitted {
                crate::npc::NpcInstantMessageVerdict::Sent
            } else {
                crate::npc::NpcInstantMessageVerdict::Gate
            },
            "{scenario}"
        );
        assert_eq!(
            number(scenario, "im_calls"),
            i64::from(admitted),
            "{scenario}: im_calls"
        );
        assert_eq!(door.taken().len(), usize::from(admitted), "{scenario}");
    }

    for (scenario, removed) in [("im-unknown-bot", false), ("im-after-remove", true)] {
        let (mut scene, owner, bot) = actions_scene();
        let door = Arc::new(SpyDoor::default());
        install_im_door(
            &mut scene,
            Some(Arc::clone(&door) as Arc<dyn InstantMessageDoor>),
        );
        if removed {
            assert!(remove_bot(&mut scene, bot, owner), "{scenario}: the remove");
        }
        let asked = if removed {
            bot
        } else {
            Uuid::from_u128(Q636_GHOST)
        };
        let verdict = im_door(
            &mut scene,
            asked,
            Uuid::from_u128(Q636_TARGET),
            "hello",
            owner,
        );
        check_gate_flags(&rows, scenario, &mut scene, asked);
        assert_eq!(
            verdict,
            crate::npc::NpcInstantMessageVerdict::Gate,
            "{scenario}: the gate refuses"
        );
        assert_eq!(number(scenario, "im_calls"), 0, "{scenario}: im_calls");
        assert!(door.taken().is_empty(), "{scenario}: nothing is sent");
    }

    // The region's stock state: no transfer module installed, so
    // `InstantMessageModule.OnInstantMessage`'s null guard (143–144) returns and
    // nothing is sent. This is the same scenario the fixture ran with a module
    // present, and the difference is the install and not the door.
    {
        let (mut scene, owner, bot) = actions_scene();
        let verdict = im_door(
            &mut scene,
            bot,
            Uuid::from_u128(Q636_TARGET),
            "hello",
            owner,
        );
        assert_eq!(
            verdict,
            crate::npc::NpcInstantMessageVerdict::NoModule,
            "a stock region installs no door"
        );
        let door = Arc::new(BoundDoor);
        install_im_door(&mut scene, Some(door));
        assert_eq!(
            im_door(
                &mut scene,
                bot,
                Uuid::from_u128(Q636_TARGET),
                "hello",
                owner
            ),
            crate::npc::NpcInstantMessageVerdict::Bound,
            "a bound refusal is reported through the frame's own shape"
        );
    }

    // `im-name-empty-without-presence` is the one scenario where the fixture and
    // Ferroan answer differently and on purpose. The pin's console route reads
    // `GetBotName` (582–588), which answers an empty string without a presence,
    // and raises the message anyway; Ferroan follows `NPCAvatar.InstantMessage`,
    // whose `Position` (242–246) reads the scene's entity for the id and throws
    // `KeyNotFoundException` there. The message never leaves the avatar at the
    // pin either, so nothing is sent here: the divergence is recorded by
    // `the_instant_message_stops_where_the_avatar_s_position_throws`.

    // --- sit: SitBotOnObject 1470–1477 --------------------------------------

    // The gate, and the module's two tests (333, 336). The fixture's parts are
    // random ids the doubled scene holds none of, so `sit_calls` is the module's
    // call into `HandleAgentRequestSit` and not a seat: Q629's
    // `move_sit_stand_verdicts_match_the_move_sit_stand_oracle` records the same
    // asymmetry and reads the state from a rezzed part instead, which
    // `the_bot_sit_and_stand_are_the_same_seat_as_q629_s` does for this door.
    for (scenario, caller, present, removed) in [
        ("sit-stranger", Uuid::from_u128(Q636_ABSENT), true, false),
        ("sit-unknown-bot", Uuid::nil(), false, false),
        ("sit-after-remove", Uuid::nil(), false, true),
        ("sit-without-presence", Uuid::nil(), true, false),
    ] {
        let (mut scene, owner, bot) = actions_scene();
        let mut asked = bot;
        if scenario == "sit-unknown-bot" {
            asked = Uuid::from_u128(Q636_GHOST);
        }
        if scenario == "sit-without-presence" {
            scene.presences.remove(&bot);
        }
        if removed {
            assert!(remove_bot(&mut scene, bot, owner), "{scenario}: the remove");
        }
        let verdict = sit_bot_door(&mut scene, asked, Uuid::from_u128(Q636_SEAT), caller);
        check_gate_flags(&rows, scenario, &mut scene, asked);
        // The door's answer is whether it ran, and the pin's method answers void
        // and throws the module's `bool` away at 1476, so a stranger, an id the
        // session never held and a bot removed between the order and the frame
        // answer false at the gate (1472–1475) while a bot whose presence is gone
        // still runs. What the last of the four records is `sit_calls 0` below:
        // the module's own gate at 336 is the scene's, and the door's gate is not.
        assert_eq!(
            verdict,
            present && !removed && caller != Uuid::from_u128(Q636_ABSENT),
            "{scenario}: the door's answer is whether it ran"
        );
        assert_eq!(number(scenario, "sit_calls"), 0, "{scenario}: sit_calls");
    }

    // `sit-owner` and `sit-part-is-not-looked-up`: the door does not look the
    // part up (1476) and neither does the module (329–346), so the sit runs over
    // an id no scene holds and the doubled presence takes the four arguments 338
    // hands it. `sit-part-is-not-looked-up`'s own `scene_object_parts 0` is the
    // doubled scene's part count, which is the point of the scenario and not a
    // Ferroan figure.
    for scenario in ["sit-owner", "sit-part-is-not-looked-up"] {
        let (mut scene, owner, bot) = actions_scene();
        let part = Uuid::from_u128(Q636_SEAT);
        let verdict = sit_bot_door(&mut scene, bot, part, owner);
        check_gate_flags(&rows, scenario, &mut scene, bot);
        // The pin's method answers void and throws the module's `bool` away at
        // 1476, so the door answers whether it ran.
        assert!(verdict, "{scenario}: the door ran");
        assert_eq!(number(scenario, "sit_calls"), 1, "{scenario}: sit_calls");
        assert!(
            flag(scenario, "sit_part_matches_order"),
            "{scenario}: the part the order named"
        );
        assert!(flag(scenario, "sit_agent_matches_bot"), "{scenario}");
        assert!(flag(scenario, "sit_offset_zero"), "{scenario}");
        assert_eq!(number(scenario, "sit_offset_x"), 0, "{scenario}");
        assert_eq!(number(scenario, "sit_offset_y"), 0, "{scenario}");
        assert_eq!(number(scenario, "sit_offset_z"), 0, "{scenario}");
    }
    assert_eq!(
        number("sit-part-is-not-looked-up", "scene_object_parts"),
        0,
        "sit-part-is-not-looked-up: the doubled scene holds no part"
    );

    // --- stand: StandBotUp 1479–1486 ----------------------------------------

    for (scenario, caller, present, removed) in [
        ("stand-stranger", Uuid::from_u128(Q636_ABSENT), true, false),
        ("stand-unknown-bot", Uuid::nil(), false, false),
        ("stand-after-remove", Uuid::nil(), false, true),
        ("stand-without-presence", Uuid::nil(), true, false),
    ] {
        let (mut scene, owner, bot) = actions_scene();
        let mut asked = bot;
        if scenario == "stand-unknown-bot" {
            asked = Uuid::from_u128(Q636_GHOST);
        }
        if scenario == "stand-without-presence" {
            scene.presences.remove(&bot);
        }
        if removed {
            assert!(remove_bot(&mut scene, bot, owner), "{scenario}: the remove");
        }
        let verdict = stand_bot_door(&mut scene, asked, caller);
        check_gate_flags(&rows, scenario, &mut scene, asked);
        // As the sit's four: the answer is whether the door ran, and the pin's
        // method answers void and throws the module's `bool` away at 1485. A bot
        // whose presence is gone still runs the door, and what that scenario
        // records is `stand_calls 0` — the module's own gate at 371 is the
        // presence's, and the door's gate is the session's.
        assert_eq!(
            verdict,
            present && !removed && caller != Uuid::from_u128(Q636_ABSENT),
            "{scenario}: the door's answer is whether it ran"
        );
        assert_eq!(
            number(scenario, "stand_calls"),
            0,
            "{scenario}: stand_calls"
        );
    }

    // `stand-owner` and `stand-after-sit`: the module's two tests (368, 371) and
    // the presence's `StandUp` (373). `stand-after-sit` sits first, so its two
    // counters are each other's evidence; what `ScenePresence.StandUp` does to an
    // unseated presence is not compiled here and is cited in
    // `frame/scene_bot_actions.rs`.
    for scenario in ["stand-owner", "stand-after-sit"] {
        let (mut scene, owner, bot) = actions_scene();
        let mut seated = false;
        if scenario == "stand-after-sit" {
            let part = rezz(
                &mut scene,
                Q636_SEAT,
                1,
                &ActionPart::new(start).sitting([0.0, 0.0, 1.0], [0.0, 0.0, 0.0, 1.0]),
            );
            assert!(
                sit_bot_door(&mut scene, bot, part, owner),
                "{scenario}: the sit"
            );
            seated = scene
                .presences
                .get(&bot)
                .is_some_and(|avatar| avatar.body.is_sitting());
        }
        let verdict = stand_bot_door(&mut scene, bot, owner);
        check_gate_flags(&rows, scenario, &mut scene, bot);
        assert!(verdict, "{scenario}: the door ran");
        assert_eq!(
            number(scenario, "stand_calls"),
            1,
            "{scenario}: stand_calls"
        );
        if scenario == "stand-after-sit" {
            assert!(seated, "{scenario}: the bot was seated a moment before");
            assert_eq!(number(scenario, "sit_calls"), 1, "{scenario}: sit_calls");
        } else {
            assert_eq!(number(scenario, "sit_calls"), 0, "{scenario}: sit_calls");
        }
    }

    // --- touch: BotTouchObject 1488–1493 ------------------------------------

    // The one door with no scene read (1488–1493): the gate is the session record
    // and the permission, and nothing else. That is why `touch-without-presence`
    // records a call where `sit-without-presence` and `stand-without-presence` do
    // not — the module's two-stage gate is the scene's and the avatar's dictionary
    // is not.
    for (scenario, caller, removed) in [
        ("touch-stranger", Uuid::from_u128(Q636_ABSENT), false),
        ("touch-unknown-bot", Uuid::nil(), false),
        ("touch-after-remove", Uuid::nil(), true),
    ] {
        let (mut scene, owner, bot) = actions_scene();
        let mut asked = bot;
        if scenario == "touch-unknown-bot" {
            asked = Uuid::from_u128(Q636_GHOST);
        }
        if removed {
            assert!(remove_bot(&mut scene, bot, owner), "{scenario}: the remove");
        }
        let verdict = touch_bot_door(&mut scene, asked, Uuid::from_u128(Q636_SEAT), caller);
        check_gate_flags(&rows, scenario, &mut scene, asked);
        assert_eq!(
            verdict,
            crate::npc::NpcTouchVerdict::Unknown,
            "{scenario}: the gate refuses and the avatar is never called"
        );
        assert!(!verdict.answered(), "{scenario}: the module answers false");
        assert_eq!(
            number(scenario, "touch_calls"),
            0,
            "{scenario}: touch_calls"
        );
    }

    // The three scenarios the gate admits: the owner, a nil caller (484) and a
    // bot whose presence is gone. `touch_calls` is the module's call into the
    // avatar (390) and has no counterpart here, because Ferroan holds no module
    // between the door and the scene; what the three blocks witness is that the
    // door ran past the gate and named the part, and then refused it. The
    // fixture's parts are `UUID.Random()` ids the doubled scene holds none of, so
    // the avatar's own lookup (170–178) is not compiled here and `touch0_answer`
    // is the stub's settable answer; Ferroan does that lookup itself, in the
    // door, and answers [`crate::npc::NpcTouchVerdict::NoPart`] where the pin's
    // avatar would return false at 176–177.
    for scenario in ["touch-owner", "touch-without-presence", "touch-nil-caller"] {
        let (mut scene, owner, bot) = actions_scene();
        if scenario == "touch-without-presence" {
            scene.presences.remove(&bot);
        }
        let part = Uuid::from_u128(Q636_SEAT);
        let verdict = touch_bot_door(
            &mut scene,
            bot,
            part,
            if scenario == "touch-nil-caller" {
                Uuid::nil()
            } else {
                owner
            },
        );
        check_gate_flags(&rows, scenario, &mut scene, bot);
        assert_eq!(
            number(scenario, "touch_calls"),
            1,
            "{scenario}: the module called the avatar"
        );
        assert!(
            flag(scenario, "touch0_part_matches_order"),
            "{scenario}: the part the order named"
        );
        assert_eq!(
            verdict,
            crate::npc::NpcTouchVerdict::NoPart,
            "{scenario}: the door ran past the gate and refused the part the \
             fixture's scene holds none of"
        );
        assert!(
            !verdict.answered(),
            "{scenario}: which is the avatar's false at 176–177, not a grab"
        );
    }

    // `touch-answer-is-the-avatar-answer` reads the module directly: it sets the
    // doubled avatar's answer and checks the module hands it through (388), and
    // the door drops it at 1492, so its own `touch0_answer true` is the stub's
    // and not a scene's. Ferroan's counterpart of the hand-through is
    // [`crate::npc::NpcTouchVerdict::answered`], which reads the grab and nothing
    // else.
    assert!(
        flag(
            "touch-answer-is-the-avatar-answer",
            "module_answer_is_the_avatar_answer"
        ),
        "touch-answer-is-the-avatar-answer: the module's answer is the avatar's"
    );
    assert_eq!(
        number("touch-answer-is-the-avatar-answer", "touch_calls"),
        1,
        "touch-answer-is-the-avatar-answer: the avatar was called"
    );

    // `touch-module-unknown-agent` is the module's own dictionary test failing
    // (390): an id the module never held answers false without reaching any
    // avatar. The gate flags it records are the real bot's, all four of them, and
    // Ferroan's counterpart of the refusal is the door's own gate answering
    // [`crate::npc::NpcTouchVerdict::Unknown`], which is `touch-unknown-bot`
    // above and not this scenario.
    {
        let (mut scene, owner, bot) = actions_scene();
        check_gate_flags(&rows, "touch-module-unknown-agent", &mut scene, bot);
        assert!(
            flag("touch-module-unknown-agent", "module_answer_is_false"),
            "touch-module-unknown-agent: the module answers false"
        );
        assert_eq!(
            number("touch-module-unknown-agent", "avatar_touch_calls"),
            0,
            "touch-module-unknown-agent: the avatar is never called"
        );
        assert_eq!(
            number("touch-module-unknown-agent", "touch_calls"),
            0,
            "touch-module-unknown-agent: and the door was never called"
        );
        assert_eq!(
            owner,
            Uuid::from_u128(Q636_OWNER),
            "the owner the gate reads"
        );
    }

    // --- all five over one bot ----------------------------------------------

    {
        let scenario = "all-five-over-one-bot";
        let (mut scene, owner, bot) = actions_scene();
        let door = Arc::new(SpyDoor::default());
        install_im_door(
            &mut scene,
            Some(Arc::clone(&door) as Arc<dyn InstantMessageDoor>),
        );
        let part = rezz(
            &mut scene,
            Q636_SCRIPTED,
            1,
            &ActionPart::new(start)
                .scripted()
                .sitting([0.0, 0.0, 1.0], [0.0, 0.0, 0.0, 1.0]),
        );
        let target = Uuid::from_u128(Q636_TARGET);
        check_gate_flags(&rows, scenario, &mut scene, bot);
        assert!(
            matches!(
                bot_chat_door(
                    &mut scene,
                    bot,
                    0,
                    crate::npc::NpcChatKind::Say,
                    "hello",
                    owner
                ),
                crate::npc::BotChatVerdict::Chat(crate::npc::NpcChatVerdict::Raised(
                    crate::npc::NpcChatRaised::Line(_)
                ))
            ),
            "{scenario}: the chat"
        );
        assert_eq!(
            im_door(&mut scene, bot, target, "hello", owner),
            crate::npc::NpcInstantMessageVerdict::Sent,
            "{scenario}: the instant message"
        );
        assert!(
            sit_bot_door(&mut scene, bot, part, owner),
            "{scenario}: the sit"
        );
        assert!(
            stand_bot_door(&mut scene, bot, owner),
            "{scenario}: the stand"
        );
        assert!(
            matches!(
                touch_bot_door(&mut scene, bot, part, owner),
                crate::npc::NpcTouchVerdict::Grabbed(_)
            ),
            "{scenario}: the touch"
        );
        check_gate_flags(&rows, scenario, &mut scene, bot);
        for key in [
            "chat_calls",
            "im_calls",
            "sit_calls",
            "stand_calls",
            "touch_calls",
        ] {
            assert_eq!(number(scenario, key), 1, "{scenario}: {key}");
        }
        assert_eq!(door.taken().len(), 1, "{scenario}: one message");
        let avatar = scene.presences.get(&bot).expect("the presence");
        assert!(
            !avatar.body.is_sitting(),
            "{scenario}: the stand cleared the seat the sit took"
        );
        assert!(
            scene.objects.view(1).is_some(),
            "{scenario}: the part the five doors named"
        );
        assert_eq!(part, Uuid::from_u128(Q636_SCRIPTED), "{scenario}: the part");
    }
}

/// The five counters a chat order leaves alone, minus the instant message's, for
/// the instant-message family.
fn check_chat_leaves_the_others_alone_but_im(
    rows: &HashMap<String, HashMap<String, String>>,
    scenario: &str,
) {
    let number = |scenario: &str, key: &str| fixture_number(rows, scenario, key);
    for key in ["broadcast_calls", "sit_calls", "stand_calls", "touch_calls"] {
        assert_eq!(number(scenario, key), 0, "{scenario}: {key}");
    }
}

// ── the rules the fixture cannot carry ────────────────────────────────────────

/// Q636: the instant message carries the bot's name and the bot's position, which
/// is the row's "an IM uses the bot's name and position", and the three fields
/// where `BotManager.SendInstantMessageForBot` (1449–1467) and
/// `NPCAvatar.InstantMessage` (202–207) differ.
///
/// The row names the avatar's method, so the two divergent fields are pinned
/// against it: `Vector3.Zero` and a `UUID.Random()` session on the console route
/// become the bot's position and a zero session here, and the fixture's
/// `im0_position_zero true` and `im0_session_id_nonzero true` are the console
/// route's own values read beside them. The name agrees on both routes while a
/// presence exists (`GetBotName` 582–588 reads the presence, the avatar reads its
/// own two fields), which is what makes the empty-name scenario a divergence and
/// not a disagreement.
#[test]
fn the_bot_instant_message_carries_the_bot_s_name_and_position() {
    let (mut scene, owner, bot) = actions_scene();
    let door = Arc::new(SpyDoor::default());
    install_im_door(
        &mut scene,
        Some(Arc::clone(&door) as Arc<dyn InstantMessageDoor>),
    );
    // The bot moved, so the position on the message is the one it holds and not
    // the one the create stored: a port reading the record's create position or a
    // zero reads differently.
    let moved = [130.5, 127.25, 26.0];
    scene
        .presences
        .get_mut(&bot)
        .expect("the presence")
        .pose
        .position = moved;

    let target = Uuid::from_u128(Q636_TARGET);
    assert_eq!(
        im_door(&mut scene, bot, target, "hello", owner),
        crate::npc::NpcInstantMessageVerdict::Sent
    );
    let sent = door.taken();
    assert_eq!(sent.len(), 1);
    let message = &sent[0];
    assert_eq!(message.from_agent_id, bot, "the sender is the bot");
    assert_eq!(
        message.from_agent_name, "Probe Bot",
        "the name is the record's"
    );
    assert_eq!(message.to_agent_id, target, "the target is the one named");
    assert_eq!(
        message.dialog,
        crate::instant_message::DIALOG_MESSAGE_FROM_AGENT,
        "MessageFromAgent, which the fixture records as the byte 0"
    );
    assert!(!message.from_group, "no group");
    assert_eq!(message.offline, 0, "the module forces it to 0 (158–159)");
    assert!(message.binary_bucket.is_empty(), "a bot's bucket is empty");
    assert_eq!(
        message.position, moved,
        "NPCAvatar.cs 206 passes Position (242–246), not Vector3.Zero"
    );
    assert_eq!(
        message.im_session_id,
        Uuid::nil(),
        "NPCAvatar.cs 206 passes UUID.Zero, not the console route's Random"
    );
    assert_ne!(message.timestamp, 0, "addTimestamp is true on both routes");
    assert_eq!(
        message.parent_estate_id, scene.region_info.estate.parent_estate_id,
        "the estate the scene holds"
    );
    assert_eq!(
        message.region_id, scene.im_region_id,
        "the region the frame holds"
    );
}

/// Q636: the instant message stops where the avatar's `Position` would throw.
///
/// `im-name-empty-without-presence` removes the presence and records the message
/// raised with an empty name, because the console route reads `GetBotName`
/// (582–588), which answers an empty string without a presence. Ferroan follows
/// `NPCAvatar.InstantMessage`, whose `Position` (242–246) reads
/// `m_scene.Entities[m_uuid].AbsolutePosition` and throws
/// `KeyNotFoundException` on an id the frame has already removed, so the message
/// never leaves the avatar there either and nothing is sent. The same divergence
/// [`crate::npc::NpcChatRaised::NoEntity`] records for the chat line.
#[test]
fn the_instant_message_stops_where_the_avatar_s_position_throws() {
    let (mut scene, owner, bot) = actions_scene();
    let door = Arc::new(SpyDoor::default());
    install_im_door(
        &mut scene,
        Some(Arc::clone(&door) as Arc<dyn InstantMessageDoor>),
    );
    let rows = bot_actions_fixture();
    let scenario = "im-name-empty-without-presence";
    assert!(
        fixture_flag(&rows, scenario, "im0_name_is_empty"),
        "{scenario}: the pin's name is empty without a presence"
    );
    assert!(
        fixture_flag(&rows, scenario, "name_was_the_presence_before"),
        "{scenario}: and it was the presence's before that"
    );
    scene.presences.remove(&bot);
    assert_eq!(
        im_door(
            &mut scene,
            bot,
            Uuid::from_u128(Q636_TARGET),
            "hello",
            owner
        ),
        crate::npc::NpcInstantMessageVerdict::NoEntity,
        "Ferroan holds no entity for an id whose presence is gone"
    );
    assert!(door.taken().is_empty(), "and sends nothing");
    // The record and the session still hold the bot, which is what separates this
    // refusal from the gate's: the gate reads the record and the permission, and
    // both are here.
    assert!(bot_state(&mut scene, bot).is_some(), "the session holds it");
    assert!(scene.npcs.contains_key(&bot), "and so does the module");
}

/// Q636: the sit and the stand through `BotManager`'s two doors are the same seat
/// and the same stand Q629's doors produce, over a part that exists.
///
/// The fixture's sit scenarios name random parts no scene holds, so what they
/// witness is the module's call and not a seat; this drives the same two doors
/// over a rezzed part and reads the state back, which is the row's "sit and stand
/// match P5.42". The seat names the part, the claim holds it, and the stand
/// clears both.
#[test]
fn the_bot_sit_and_stand_are_the_same_seat_as_q629_s() {
    let (mut scene, owner, bot) = actions_scene();
    let start = [128.0, 128.0, 25.0];
    let part = rezz(
        &mut scene,
        Q636_SEAT,
        1,
        &ActionPart::new(start).sitting([0.0, 0.0, 1.0], [0.0, 0.0, 0.0, 1.0]),
    );
    assert!(sit_bot_door(&mut scene, bot, part, owner), "the sit ran");
    let seated = scene.presences.get(&bot).expect("the presence");
    assert_eq!(
        seated.body.sitting_on().expect("the seat").part,
        part,
        "the seat names the part the order named, as sit_part_matches_order records"
    );
    assert_eq!(
        scene.sit_claims.get(&part),
        Some(&bot),
        "the occupancy names the bot"
    );
    assert!(seated.body.is_sitting(), "and the sitting flags are set");

    assert!(stand_bot_door(&mut scene, bot, owner), "the stand ran");
    let standing = scene.presences.get(&bot).expect("the presence");
    assert!(
        standing.body.sitting_on().is_none(),
        "the seat cleared, as the stand does at the pin (3423)"
    );
    assert!(!standing.body.is_sitting(), "and the sitting flags with it");
    assert!(
        !scene.sit_claims.contains_key(&part),
        "the occupancy went with the stand"
    );

    // Standing a bot that was never seated runs anyway: the pin's
    // `ScenePresence.StandUp` (3334–3436) clears the sit state it finds and runs
    // its ground half when there is none, which is the row's "standing when not
    // seated". `ScenePresence.cs` is not compiled into the oracle, so that half
    // is cited and not recorded; what is witnessed here is that the door runs and
    // leaves the presence standing.
    let (mut scene, owner, bot) = actions_scene();
    assert!(
        stand_bot_door(&mut scene, bot, owner),
        "the stand ran over a bot that was never seated"
    );
    let avatar = scene.presences.get(&bot).expect("the presence");
    assert!(
        !avatar.body.is_sitting() && avatar.body.sitting_on().is_none(),
        "and it is standing"
    );
}

/// Q636: the touch reads the part it names, and a child part is touchable through
/// its root's scripts while the grab names the child.
///
/// This is the brief's "touch on a child part and which part's script gets the
/// event". [`crate::npc::touchable`]'s second step (`NPCAvatar.cs` 175–176) makes
/// a child of a scripted root touchable with the child itself unscripted, and the
/// [`crate::npc::NpcTouch`] names the child — its own local id and uuid, and the
/// root's group position as the second call's — so the delivery decides which
/// scripts hear it. The delivery is Q837's post walk and not this row's, and the
/// part's `PassTouches` is carried for it to read.
#[test]
fn the_bot_touch_reads_the_part_it_names() {
    let (mut scene, owner, bot) = actions_scene();
    let start = [128.0, 128.0, 25.0];

    // A scripted root and an unscripted child, linked. The child is the one the
    // order names, so the touchability test's first step fails and its second
    // step is the root's.
    let root = rezz(&mut scene, Q636_ROOT, 1, &ActionPart::new(start).scripted());
    let child = rezz(
        &mut scene,
        Q636_CHILD,
        2,
        &ActionPart::new([start[0] + 2.0, start[1], start[2]]).offset([1.5, -2.25, 0.75]),
    );
    link_pair(&mut scene, 1, 2);

    let verdict = touch_bot_door(&mut scene, bot, child, owner);
    let crate::npc::NpcTouchVerdict::Grabbed(grab) = verdict else {
        panic!("a child of a scripted root is touchable, and the grab was raised");
    };
    assert_eq!(grab.part, child, "the grab names the child, not the root");
    assert_eq!(
        grab.local_id, 2,
        "and its local id, which the grab's calls read"
    );
    assert_ne!(grab.local_id, 1, "which is not the root's");
    close3(
        "the offset the avatar negates (186)",
        grab.offset,
        [-1.5, 2.25, -0.75],
    );
    close3(
        "the root's group position, which the second call carries (191)",
        grab.root_position,
        start,
    );
    assert_eq!(
        grab.surface,
        crate::npc::NpcTouchSurface::invalid(),
        "the surface arguments all three calls carry (178–185)"
    );
    assert!(!grab.pass_touches, "the part passes no touches");
    assert_eq!(
        root,
        Uuid::from_u128(Q636_ROOT),
        "the root is the one the child's group names"
    );

    // The same child against an unscripted root refuses, which is the first step
    // and the second together (174–178).
    let (mut scene, owner, bot) = actions_scene();
    let plain_root = rezz(&mut scene, Q636_ROOT, 1, &ActionPart::new(start));
    let plain_child = rezz(&mut scene, Q636_CHILD, 2, &ActionPart::new(start));
    link_pair(&mut scene, 1, 2);
    assert_eq!(
        touch_bot_door(&mut scene, bot, plain_child, owner),
        crate::npc::NpcTouchVerdict::NotTouchable,
        "neither the child nor its root holds a script"
    );
    assert_eq!(
        touch_bot_door(&mut scene, bot, plain_root, owner),
        crate::npc::NpcTouchVerdict::NotTouchable,
        "and a root that is not touchable answers without a second test"
    );

    // An unknown uuid and a part the store no longer hold refuse without a word,
    // as the sit's null part does (170–172, cited).
    let (mut scene, owner, bot) = actions_scene();
    rezz(
        &mut scene,
        Q636_SCRIPTED,
        1,
        &ActionPart::new(start).scripted(),
    );
    assert_eq!(
        touch_bot_door(&mut scene, bot, Uuid::from_u128(Q636_ABSENT), owner),
        crate::npc::NpcTouchVerdict::NoPart,
        "an unknown uuid"
    );

    // The mask test itself, over the four shapes the pin's two steps produce,
    // since the frame cannot build a child whose root is gone.
    assert!(crate::npc::touchable(true, false, true), "a scripted root");
    assert!(
        crate::npc::touchable(false, true, false),
        "an unscripted child"
    );
    assert!(
        crate::npc::touchable(true, true, false),
        "and a scripted one"
    );
    assert!(
        !crate::npc::touchable(false, false, false),
        "an unscripted child of an unscripted root"
    );
    assert!(
        !crate::npc::touchable(false, true, true),
        "a root is its own group, so the second step is not its"
    );
}

/// Q636: the chat door refuses a line past its bound on the caller's thread,
/// before the gate is read and before the text is copied, as Q630's does. The
/// bound is `region.npc-chat-bytes` under the route [`crate::npc::CHAT_ROUTE`]
/// names, one bound and one cut serving both doors.
#[test]
fn the_bot_chat_door_refuses_a_line_past_its_bound() {
    let _limits = crate::parcels::limits_lock();
    let frame = TerrainFrame::start_without_map().unwrap();
    let owner = Uuid::from_u128(Q636_OWNER);
    let bot = frame
        .create_bot(bot_input(owner, Uuid::nil(), "", true))
        .unwrap()
        .blocking_wait()
        .unwrap()
        .expect("the bot");

    let at_bound = "a".repeat(crate::npc::CHAT_BYTES - 1);
    assert!(
        matches!(
            frame
                .bot_chat(bot, 0, crate::npc::NpcChatKind::Say, &at_bound, owner)
                .unwrap()
                .blocking_wait()
                .unwrap(),
            crate::npc::BotChatVerdict::Chat(crate::npc::NpcChatVerdict::Raised(
                crate::npc::NpcChatRaised::Line(_)
            ))
        ),
        "a line of {} bytes is admitted",
        at_bound.len()
    );

    let over = "a".repeat(crate::npc::CHAT_BYTES + 1);
    assert_eq!(
        frame
            .bot_chat(bot, 0, crate::npc::NpcChatKind::Say, &over, owner)
            .unwrap()
            .blocking_wait()
            .unwrap(),
        crate::npc::BotChatVerdict::PastBound,
        "a line of {} bytes is refused",
        over.len()
    );

    // The refusal precedes the gate, so a stranger asking for an over-long line
    // is refused on the bound and not on the permission, and the answer carries
    // neither verdict.
    assert_eq!(
        frame
            .bot_chat(
                bot,
                0,
                crate::npc::NpcChatKind::Say,
                &over,
                Uuid::from_u128(Q636_ABSENT)
            )
            .unwrap()
            .blocking_wait()
            .unwrap(),
        crate::npc::BotChatVerdict::PastBound,
        "the bound is charged before the gate is read"
    );

    // A multibyte line is charged in bytes, the unit the bound counts.
    assert_eq!(
        frame
            .bot_chat(
                bot,
                0,
                crate::npc::NpcChatKind::Shout,
                &"é".repeat(2049),
                owner
            )
            .unwrap()
            .blocking_wait()
            .unwrap(),
        crate::npc::BotChatVerdict::PastBound,
        "a multibyte line is charged in bytes"
    );
    assert!(
        matches!(
            frame
                .bot_chat(
                    bot,
                    0,
                    crate::npc::NpcChatKind::Whisper,
                    &"é".repeat(2048),
                    owner
                )
                .unwrap()
                .blocking_wait()
                .unwrap(),
            crate::npc::BotChatVerdict::Chat(crate::npc::NpcChatVerdict::Raised(
                crate::npc::NpcChatRaised::Line(_)
            ))
        ),
        "a line of exactly the bound is admitted"
    );
}

/// Q636: the instant-message door cuts its text on a character border, as the
/// object path's does, and the cut precedes the copy the handler makes. The pin
/// bounds nothing here (`BotManager.cs` 1449–1467 hands the text to
/// `GridInstantMessage` whole), so the cut is Ferroan's and every `im0_message`
/// the fixture recorded sits under it.
///
/// The bound is the object path's own — `script.instant-message-bytes` under the
/// route `instant-message` names — and no second limit is owed: this row adds a
/// door over a bound that already has a file under `docs/limits/`.
#[test]
fn the_instant_message_door_cuts_its_text_on_a_character_border() {
    let _limits = crate::parcels::limits_lock();
    let frame = TerrainFrame::start_without_map().unwrap();
    let owner = Uuid::from_u128(Q636_OWNER);
    let bot = frame
        .create_bot(bot_input(owner, Uuid::nil(), "", true))
        .unwrap()
        .blocking_wait()
        .unwrap()
        .expect("the bot");
    let door = Arc::new(SpyDoor::default());
    frame
        .set_instant_message_door(Some(Arc::clone(&door) as Arc<dyn InstantMessageDoor>))
        .unwrap()
        .blocking_wait()
        .unwrap();
    let target = Uuid::from_u128(Q636_TARGET);

    // A line past the bound arrives cut, and the cut is exactly the bound.
    let long = "a".repeat(crate::instant_message::MESSAGE_BYTES + 200);
    assert_eq!(
        frame
            .send_instant_message_for_bot(bot, target, &long, owner)
            .unwrap()
            .blocking_wait()
            .unwrap(),
        crate::npc::NpcInstantMessageVerdict::Sent,
        "the cut line is sent, not refused"
    );
    let sent = door.taken();
    assert_eq!(sent.len(), 1, "one message");
    assert_eq!(
        sent[0].message.len(),
        crate::instant_message::MESSAGE_BYTES,
        "the handler received the cut one"
    );
    assert_eq!(
        sent[0].message,
        "a".repeat(crate::instant_message::MESSAGE_BYTES),
        "and the cut is the bound's own bytes"
    );

    // A multibyte character is dropped whole: the cut stops one character short
    // of the bound and not further, so no partial character reaches the door.
    let wide = "é".repeat(crate::instant_message::MESSAGE_BYTES);
    let cut = crate::instant_message::cap_message(&wide);
    assert!(
        cut.len() <= crate::instant_message::MESSAGE_BYTES,
        "the cut is under the bound"
    );
    assert!(
        cut.len() + 2 > crate::instant_message::MESSAGE_BYTES,
        "and it stopped one two-byte character short, not further"
    );
    assert_eq!(
        frame
            .send_instant_message_for_bot(bot, target, &wide, owner)
            .unwrap()
            .blocking_wait()
            .unwrap(),
        crate::npc::NpcInstantMessageVerdict::Sent
    );
    let sent = door.taken();
    assert_eq!(sent.len(), 2, "the second message arrived too");
    assert_eq!(
        sent[1].message.len(),
        cut.len(),
        "the multibyte cut is what the handler received"
    );

    // A line under the bound arrives whole: the cut is not a trim of every line.
    assert_eq!(
        frame
            .send_instant_message_for_bot(bot, target, "hello", owner)
            .unwrap()
            .blocking_wait()
            .unwrap(),
        crate::npc::NpcInstantMessageVerdict::Sent
    );
    let sent = door.taken();
    assert_eq!(sent[2].message, "hello", "the short line is untouched");
}
