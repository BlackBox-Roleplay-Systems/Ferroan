// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q639's (P5.47b) bot collision registration against the pin:
//! `fixtures/npc/bot-collision.txt`, written by `tools/npc-oracle` from the
//! pinned `BotManager.cs`, `IBotManager.cs`, `NPCModule.cs` and `INPCModule.cs`
//! at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, and compared here over
//! the internal `Scene` the two doors (`BotManager.cs` 1801–1815), the
//! subscription and the dissubscription (852–862, 864–870), the navigation
//! poll's lazy attach (823–836) and the remove join's unsubscribe (564) drive.
//!
//! The pin's two doors answer void, so what one order witnesses is the record's
//! fields and the actor's own subscription, and this crate holds the first and
//! not the second: [`crate::bot::BotRecord`]'s `collision_event_host` (103) and
//! `collision_bridge` (125–126), the bridge being the state Q842b's delivery
//! will subscribe through. Every state line below is read off those two and off
//! the seat's [`Body::has_actor`](crate::motion::Body), which is the pin's
//! `sp?.PhysicsActor != null` (855–857) read the way `scene_bot_collision.rs`
//! reads it. One block is read off a record the session no longer holds:
//! `RemoveBot` drops it at 569–570 two statements after the unsubscribe at 564,
//! and the remove hands the record back the way the pin's oracle holds its
//! `BotData` past the removal.
//!
//! The rig is the oracle's `CollisionScene()`: a fresh region, the poll stopped,
//! a seated owner and one bot. One divergence is load-bearing and is the rig's
//! to carry. The doubled `ScenePresence.PhysicsActor` is an unset auto property,
//! so in the fixture a bot straight out of a create is **not** physical and the
//! not-physical case is the default one; a Ferroan body is built with an actor
//! (`motion.rs` 541), so [`set_physical`] takes it off to agree. Which case is
//! the default is the double's, not the pin's: a real presence carries an actor
//! from arrival, which is what `scene_bot_collision.rs`'s header records.
//!
//! Three families of key are not compared, each named in
//! [`skip_reason`], and one scenario is not driven at all, named in
//! [`UNDRIVABLE`]. [`the_collision_fixture_accounts_for_every_key`] walks all
//! nineteen scenarios' rows and panics on a key neither names, so a fixture the
//! oracle grows cannot pass this file unread.

use super::*;

// ── the test's own ids ────────────────────────────────────────────────────────

// The oracle draws `UUID.Random()` for the owner, the hosts, the stranger and
// the ghost, and the fixture records no id: a host is witnessed by reference
// (`host_is_the_group`, `host_is_not_the_first_group`) and not by value. These
// are the test's own, as Q638's are.
const Q639_OWNER: u128 = 0x639_0001;
const Q639_HOST_FIRST: u128 = 0x639_0002;
const Q639_HOST_SECOND: u128 = 0x639_0003;
const Q639_HOST_INTRUDER: u128 = 0x639_0004;
const Q639_STRANGER: u128 = 0x639_0005;
const Q639_GHOST: u128 = 0x639_0006;
// The second owner is not the oracle's: no scenario parts the two records, so
// the state below is reached by the rig writing the record the door reads.
const Q639_SECOND_OWNER: u128 = 0x639_0007;

fn owner_id() -> Uuid {
    Uuid::from_u128(Q639_OWNER)
}

/// The first host a scenario registers, the pin's `CollisionHost()` (`Program.cs`).
fn host_first() -> Uuid {
    Uuid::from_u128(Q639_HOST_FIRST)
}

/// A second, distinct host, so a stored host can be told which registration put
/// it there (1805's plain assignment over 854's early return).
fn host_second() -> Uuid {
    Uuid::from_u128(Q639_HOST_SECOND)
}

/// The intruder group: a caller with no permission over this bot's record brings
/// one of its own, and the record's host must not take it (276–282).
fn host_intruder() -> Uuid {
    Uuid::from_u128(Q639_HOST_INTRUDER)
}

fn stranger_id() -> Uuid {
    Uuid::from_u128(Q639_STRANGER)
}

/// An id the session never held: `GetBot` (267–274) answers null for it, which
/// is where the gate stops and no record is built.
fn ghost_id() -> Uuid {
    Uuid::from_u128(Q639_GHOST)
}

/// An owner the create never wrote: the id an id reused after a `DeleteNPC`
/// carries on its avatar (`NPCAvatar.cs` 88, 96) and not on its
/// `BotData.OwnerID` (64, written at 544), so the two records part.
fn second_owner_id() -> Uuid {
    Uuid::from_u128(Q639_SECOND_OWNER)
}

// ── the rig ───────────────────────────────────────────────────────────────────

/// The oracle's `CollisionScene()`: a bare frame, a seated owner and one bot,
/// with the navigation poll stopped. Ferroan holds no poll timer, so a stopped
/// poll is what [`bare_scene`] already is and the lazy attach is driven by hand
/// through [`nav_poll`], the way the oracle drives `NavPollTick` and Q634's
/// navigation verdicts do.
///
/// The bot comes back **without** a physics actor, which is the doubled
/// presence's default and not Ferroan's: a body is built with one
/// (`motion.rs` 541), so the last statement takes it off and the rig's
/// not-physical case is the default one, as the fixture's is. A scenario that
/// makes the bot physical says so with [`set_physical`].
fn collision_scene() -> (Scene, Uuid, Uuid) {
    let mut scene = bare_scene();
    let owner = owner_id();
    seat_owner(&mut scene, owner, 1);
    let bot = create_bot(&mut scene, bot_input(owner, Uuid::nil(), "", true)).expect("the bot");
    set_physical(&mut scene, bot, false);
    (scene, owner, bot)
}

/// [`collision_scene`] with the two records parted: the NPC module's record
/// carries [`second_owner_id`] and the session's still carries the create's own
/// owner. This is the state an id reused after a `DeleteNPC` leaves, and the
/// two families of doors read a different one of the two.
///
/// The write is the rig's and not a door's, and the reason is the pin's own.
/// `create_bot` (`frame.rs` 23406) writes **one** owner to both records —
/// `create_npc` at 23443 and `bots.store` at 23454 take the same `npc_owner` —
/// and no create this frame offers can part them: `CreateNPC`'s ten-argument
/// form (`NPCModule.cs` 158–160) takes a caller-chosen agent id beside its own
/// owner, 168–176 refuses a chosen id only against a **live** presence, and
/// `DeleteNPC` (417–449, the removal at 438) touches `m_avatars` alone, so the
/// part comes from a delete door the create path does not run. The field
/// written is the one `CheckPermissions` reads (456 over 482–486) and the one
/// [`Scene::npc_check_permissions`] (`frame/scene_npc_movement.rs` 103–107)
/// reads off it.
fn parted_scene() -> (Scene, Uuid, Uuid) {
    let (mut scene, owner, bot) = collision_scene();
    scene
        .npcs
        .get_mut(&bot)
        .expect("the NPC record for the bot the create made")
        .owner = second_owner_id();
    (scene, owner, bot)
}

/// The pin's `presence.PhysicsActor = CollisionActor()` and its absence: the
/// first is what a scenario does to make the physical case, the second is what
/// [`collision_scene`] leaves the bot as.
fn set_physical(scene: &mut Scene, bot: Uuid, actor: bool) {
    scene
        .presences
        .get_mut(&bot)
        .unwrap_or_else(|| panic!("the seat for {bot}"))
        .body
        .set_actor(actor);
}

fn has_actor(scene: &Scene, bot: Uuid) -> bool {
    scene
        .presences
        .get(&bot)
        .is_some_and(|avatar| avatar.body.has_actor())
}

/// `world.Scene.Presences.Remove(bot)` (Q628's `move-record-without-presence`
/// does the same): the record and the NPC entry stay, the seat goes, and
/// `GetBotSP` (317–321) answers null for a bot the subscription then refuses.
fn drop_presence(scene: &mut Scene, bot: Uuid) {
    scene.presences.remove(&bot);
}

/// One navigation poll, the pin's `NavPoll(world)` over `NavPollTick` (751–836).
fn nav_poll(scene: &mut Scene) {
    scene.nav_poll(None);
}

// ── the doors ─────────────────────────────────────────────────────────────────

/// `BotManager.BotRegisterForCollisionEvents` (1801–1807) through the frame's
/// dispatch arm. The answer is Ferroan's own — the pin's method is void — and is
/// whether the gate ran, which the fixture witnesses through the record's fields
/// and not through a return value.
fn register_collision(scene: &mut Scene, bot: Uuid, host: Uuid, caller: Uuid) -> bool {
    let (reply, done) = pending();
    assert!(answer(
        Request::BotRegisterCollision {
            bot,
            host,
            caller,
            reply,
        },
        scene,
        None,
        &[],
        0,
        no_physics(),
        None
    ));
    done.blocking_wait().unwrap()
}

/// `BotManager.BotDeregisterFromCollisionEvents` (1809–1815), behind the same
/// gate. `host` is the pin's `hostGroup`, which 1809–1815 does not compare
/// against the stored host; `None` is the pin's null argument, and
/// `collision-deregister-ignores-host-argument` drives both.
fn deregister_collision(scene: &mut Scene, bot: Uuid, host: Option<Uuid>, caller: Uuid) -> bool {
    let (reply, done) = pending();
    assert!(answer(
        Request::BotDeregisterCollision {
            bot,
            host,
            caller,
            reply,
        },
        scene,
        None,
        &[],
        0,
        no_physics(),
        None
    ));
    done.blocking_wait().unwrap()
}

// ── the fixture ───────────────────────────────────────────────────────────────

/// The bot-collision fixture, parsed into one row map per scenario, as
/// [`bot_outfits_tags_fixture`] reads the bot-outfits-tags one's. Every one of
/// the nineteen is required, so a fixture the oracle loses a scenario from fails
/// here and not only in the comparison below.
fn bot_collision_fixture() -> HashMap<String, HashMap<String, String>> {
    let table = include_str!("../../../../../fixtures/npc/bot-collision.txt");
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
        "collision-create-registers-no-host",
        "collision-register-physical",
        "collision-register-without-physics",
        "collision-register-without-presence",
        "collision-register-twice-attached",
        "collision-register-second-host-wins",
        "collision-lazy-attach",
        "collision-lazy-attach-skips-hostless",
        "collision-deregister",
        "collision-deregister-ignores-host-argument",
        "collision-deregister-never-registered",
        "collision-register-stranger",
        "collision-register-nil-caller",
        "collision-register-unknown-bot",
        "collision-deregister-stranger",
        "collision-deregister-nil-caller",
        "collision-deregister-unknown-bot",
        "collision-remove-after-register",
        "collision-remove-region",
    ] {
        assert!(rows.contains_key(required), "the fixture lost {required}");
    }
    rows
}

// ── what the registration decided, read off the fixture ───────────────────────

/// The four gates every scenario that records them reads: the session's record
/// (`GetBot` 267–274), `IsBot` (576–580) over the same dictionary, the NPC
/// module's hold of the id (`NPCModule.GetNPC`) and the scene's presence list.
/// As Q636's, Q637's and Q638's do, the first two are one answer here and saying
/// so is the point, since a gate keyed on the NPC record alone would pass a
/// stranger scenario and fail these.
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

/// The six of a `CollisionState(run, prefix, …)` block's eight keys that
/// [`crate::bot::BotRecord`] answers, read off `record` and not off the session.
/// `host` is the group the block means the record to hold, so a `None`
/// expectation asks for no host and `host_is_the_group` then reads the same true
/// as `host_null` — the pin's `ReferenceEquals(stored, null)` and Ferroan's
/// `== None` are one test.
///
/// The two subscriber counts are the block's other two keys and are on
/// [`skip_reason`]'s list: Ferroan's record carries one `bool` for the bridge and
/// no subscriber list, so the pin's 0 and 1 are one state here.
fn check_state_block(
    rows: &HashMap<String, HashMap<String, String>>,
    scenario: &str,
    prefix: &str,
    record: &crate::bot::BotRecord,
    physical: bool,
    host: Option<Uuid>,
) {
    let stored = record.collision_event_host;
    let bridged = record.collision_bridge;
    for (key, ferroan) in [
        (format!("{prefix}host_null"), stored.is_none()),
        (format!("{prefix}host_is_the_group"), stored == host),
        // 125–126: the subscription sets both fields or neither, and 868–869
        // clears both, so the pin's actor field and its handler field are one
        // answer and Ferroan's one `bool` is that answer.
        (format!("{prefix}bridge_actor_null"), !bridged),
        (
            format!("{prefix}bridge_actor_is_presence_actor"),
            bridged && physical,
        ),
        (format!("{prefix}handler_null"), !bridged),
        (format!("{prefix}handler_attached"), bridged),
    ] {
        assert_eq!(
            fixture_flag(rows, scenario, &key),
            ferroan,
            "{scenario}: {key}"
        );
    }
}

/// One block read off the record the session still holds, which is every scenario
/// but the remove's.
fn check_collision_state(
    rows: &HashMap<String, HashMap<String, String>>,
    scenario: &str,
    prefix: &str,
    scene: &mut Scene,
    bot: Uuid,
    host: Option<Uuid>,
) {
    let Some(record) = bot_state(scene, bot) else {
        panic!("{scenario}: {prefix} the session holds no record to read");
    };
    let physical = has_actor(scene, bot);
    check_state_block(rows, scenario, prefix, &record, physical, host);
}

/// The host the record holds, read through the state door.
fn collision_host(scene: &mut Scene, bot: Uuid) -> Option<Uuid> {
    bot_state(scene, bot).and_then(|record| record.collision_event_host)
}

// ── what is not compared, and why ─────────────────────────────────────────────

/// The scenario this crate cannot drive. `RemoveRegion` (`BotManager.cs`
/// 235–249) unsubscribes every bot of one scene (242), drops the records (244)
/// and unregisters the module interface (249); the frame holds no
/// bot-region-removal walk to run it against, which `src/bot.rs`'s `m_bots` note
/// and [docs/found/Q639.md](../../../../../docs/found/Q639.md) both record. Its
/// thirty-six keys are the fixture's largest block and none of them is compared:
/// the walk below reaches it only by skipping the scenario whole.
const UNDRIVABLE: [&str; 1] = ["collision-remove-region"];

/// A key of the fixture this file does not compare, with the witness Ferroan has
/// no counterpart for. Every one is a doubled object's own state: the actor's
/// subscriber list, the record's delegate and actor references, and the
/// doubled region's persistence manager.
fn skip_reason(key: &str) -> Option<&'static str> {
    if key.ends_with("presence_actor_subscribers") || key.ends_with("actor_subscribers") {
        // 861 and 867 add and remove a handler on the actor itself, and the two
        // counts are the only keys that witness the `+=` and the `-=`. Ferroan's
        // bridge is one `bool` on the record with no handler list behind it, so
        // a subscriber and none are the same state; the guard that keeps a
        // second subscription from attaching twice (`scene_bot_collision.rs`'s
        // 854) is covered by `bot.rs`'s own subscription test instead.
        return Some("the doubled actor's subscriber count");
    }
    match key {
        "handler_instance_unchanged" => Some("the pin's delegate instance"),
        "bridge_actor_unchanged" => Some("the pin's actor reference"),
        "persistence_notified" => Some("the doubled region's persistence manager"),
        _ => None,
    }
}

/// A key this file compares: one of the six state lines [`check_collision_state`]
/// reads, or one of the gates and rig facts the scenario blocks read directly.
fn is_compared(key: &str) -> bool {
    matches!(
        key,
        "record_present"
            | "is_bot"
            | "module_record_present"
            | "presence_present"
            | "record_absent"
            | "records"
            | "presence_actor_null"
            | "presence_actor_still_set"
            | "presence_absent"
            | "ghost_record_absent"
            | "ghost_is_bot"
            | "ghost_presence_absent"
            | "caller_is_not_the_owner"
            | "host_is_not_the_first_group"
    ) || key.ends_with("host_null")
        || key.ends_with("host_is_the_group")
        || key.ends_with("bridge_actor_null")
        || key.ends_with("bridge_actor_is_presence_actor")
        || key.ends_with("handler_null")
        || key.ends_with("handler_attached")
}

/// The fixture's every key is either compared or named, and the walk visits all
/// nineteen scenarios. A key the oracle grows lands here as a panic and not as a
/// line the comparison quietly stops reading.
#[test]
fn the_collision_fixture_accounts_for_every_key() {
    let rows = bot_collision_fixture();
    assert_eq!(rows.len(), 19, "the fixture's scenario count moved");
    let mut walked = 0;
    let mut compared = 0;
    let mut skipped = 0;
    for (scenario, row) in &rows {
        if UNDRIVABLE.contains(&scenario.as_str()) {
            continue;
        }
        walked += 1;
        for key in row.keys() {
            if let Some(reason) = skip_reason(key) {
                skipped += 1;
                assert!(!reason.is_empty(), "{scenario}: {key}");
            } else if is_compared(key) {
                compared += 1;
            } else {
                panic!(
                    "{scenario} carries {key}, which neither the comparison nor the skip list names"
                );
            }
        }
    }
    assert_eq!(
        walked,
        19 - UNDRIVABLE.len(),
        "the walk skipped a named scenario"
    );
    assert!(
        compared > 100 && skipped > 60,
        "the walk read {compared} and skipped {skipped}"
    );
}

// ── the comparison ────────────────────────────────────────────────────────────

/// Q639's nineteen scenarios through the frame's doors, the navigation poll and
/// the remove join, each block driving the rig the oracle drove its doubled
/// world to and comparing every key [`is_compared`] names.
#[test]
fn bot_collision_matches_the_bot_collision_oracle() {
    let rows = bot_collision_fixture();

    // ── BotManager.cs 423–431: a create registers no host ────────────────────

    {
        let scenario = "collision-create-registers-no-host";
        let (mut scene, _owner, bot) = collision_scene();
        check_gate_flags(&rows, scenario, &mut scene, bot);
        assert_eq!(
            fixture_flag(&rows, scenario, "presence_actor_null"),
            !has_actor(&scene, bot),
            "{scenario}: presence_actor_null"
        );
        check_collision_state(&rows, scenario, "created_", &mut scene, bot, None);
    }

    // ── 1801–1807 over 852–862: the registration door ────────────────────────

    {
        let scenario = "collision-register-physical";
        let (mut scene, owner, bot) = collision_scene();
        set_physical(&mut scene, bot, true);
        let host = host_first();
        assert!(
            register_collision(&mut scene, bot, host, owner),
            "{scenario}: the owner's door is admitted"
        );
        check_gate_flags(&rows, scenario, &mut scene, bot);
        check_collision_state(&rows, scenario, "registered_", &mut scene, bot, Some(host));
    }

    {
        // 855–857: no actor, so the host stands and the bridge does not, and the
        // poll's lazy attach is what 823–836 exists for.
        let scenario = "collision-register-without-physics";
        let (mut scene, owner, bot) = collision_scene();
        let host = host_first();
        assert!(
            register_collision(&mut scene, bot, host, owner),
            "{scenario}: the owner's door is admitted"
        );
        check_collision_state(&rows, scenario, "registered_", &mut scene, bot, Some(host));
        assert_eq!(
            fixture_flag(&rows, scenario, "presence_actor_null"),
            !has_actor(&scene, bot),
            "{scenario}: presence_actor_null"
        );
    }

    {
        // The other half of 856's null-conditional: `GetBotSP` (317–321) answers
        // null once the seat is gone, so the door is still admitted — the gate
        // reads the session and the NPC module, not the presence — stores the
        // host, and bridges nothing. One poll cannot fix it.
        let scenario = "collision-register-without-presence";
        let (mut scene, owner, bot) = collision_scene();
        set_physical(&mut scene, bot, true);
        drop_presence(&mut scene, bot);
        let host = host_first();
        assert!(
            register_collision(&mut scene, bot, host, owner),
            "{scenario}: the owner's door is admitted"
        );
        check_collision_state(&rows, scenario, "registered_", &mut scene, bot, Some(host));
        nav_poll(&mut scene);
        check_collision_state(&rows, scenario, "after_poll_", &mut scene, bot, Some(host));
        assert_eq!(
            fixture_flag(&rows, scenario, "presence_absent"),
            !scene.presences.contains_key(&bot),
            "{scenario}: presence_absent"
        );
    }

    {
        // 854: a second registration over an attached bridge answers at the first
        // guard, and the host it was given is the one stored.
        let scenario = "collision-register-twice-attached";
        let (mut scene, owner, bot) = collision_scene();
        set_physical(&mut scene, bot, true);
        let host = host_first();
        assert!(
            register_collision(&mut scene, bot, host, owner),
            "{scenario}: the first door"
        );
        check_collision_state(&rows, scenario, "first_", &mut scene, bot, Some(host));
        assert!(
            register_collision(&mut scene, bot, host, owner),
            "{scenario}: the second door"
        );
        check_collision_state(&rows, scenario, "second_", &mut scene, bot, Some(host));
    }

    {
        // 1805's assignment runs before 854's guard, so the second group is the
        // one stored and the bridge the first put up stays up.
        let scenario = "collision-register-second-host-wins";
        let (mut scene, owner, bot) = collision_scene();
        set_physical(&mut scene, bot, true);
        let first = host_first();
        let second = host_second();
        assert!(
            register_collision(&mut scene, bot, first, owner),
            "{scenario}: the first door"
        );
        check_collision_state(&rows, scenario, "first_", &mut scene, bot, Some(first));
        assert!(
            register_collision(&mut scene, bot, second, owner),
            "{scenario}: the second door"
        );
        check_collision_state(&rows, scenario, "second_", &mut scene, bot, Some(second));
        assert_eq!(
            fixture_flag(&rows, scenario, "host_is_not_the_first_group"),
            collision_host(&mut scene, bot) != Some(first),
            "{scenario}: host_is_not_the_first_group"
        );
    }

    // ── 823–836: the poll's lazy attach ──────────────────────────────────────

    {
        let scenario = "collision-lazy-attach";
        let (mut scene, owner, bot) = collision_scene();
        let host = host_first();
        assert!(
            register_collision(&mut scene, bot, host, owner),
            "{scenario}: the owner's door is admitted"
        );
        check_collision_state(
            &rows,
            scenario,
            "before_actor_",
            &mut scene,
            bot,
            Some(host),
        );
        set_physical(&mut scene, bot, true);
        nav_poll(&mut scene);
        check_collision_state(&rows, scenario, "after_poll_", &mut scene, bot, Some(host));
    }

    {
        // The collect (826–833) takes a host and no bridge, so a bot that
        // registered nothing is not in the list and one poll attaches nothing to
        // it, while the registered bot's bridge stays where it was. Both blocks
        // are read after the poll, as the oracle reads them.
        let scenario = "collision-lazy-attach-skips-hostless";
        let (mut scene, owner, bot) = collision_scene();
        set_physical(&mut scene, bot, true);
        let host = host_first();
        assert!(
            register_collision(&mut scene, bot, host, owner),
            "{scenario}: the owner's door is admitted"
        );
        let second = create_bot(&mut scene, bot_input(owner, Uuid::nil(), "", true))
            .expect("the second bot");
        set_physical(&mut scene, second, true);
        nav_poll(&mut scene);
        check_collision_state(&rows, scenario, "registered_", &mut scene, bot, Some(host));
        check_collision_state(&rows, scenario, "hostless_", &mut scene, second, None);
        assert_eq!(
            fixture_number(&rows, scenario, "records"),
            scene.bots.ids().len() as i64,
            "{scenario}: records"
        );
    }

    // ── 1809–1815 over 864–870: the deregistration door ──────────────────────

    {
        let scenario = "collision-deregister";
        let (mut scene, owner, bot) = collision_scene();
        set_physical(&mut scene, bot, true);
        let host = host_first();
        assert!(
            register_collision(&mut scene, bot, host, owner),
            "{scenario}: the owner's door is admitted"
        );
        check_collision_state(&rows, scenario, "registered_", &mut scene, bot, Some(host));
        assert!(
            deregister_collision(&mut scene, bot, Some(host), owner),
            "{scenario}: the owner's door is admitted"
        );
        check_collision_state(&rows, scenario, "deregistered_", &mut scene, bot, None);
        // 867 takes the handler off the actor and 869 nulls the record's own
        // reference; the presence keeps the actor it walks on.
        assert_eq!(
            fixture_flag(&rows, scenario, "presence_actor_still_set"),
            has_actor(&scene, bot),
            "{scenario}: presence_actor_still_set"
        );
    }

    {
        // The pin's quirk in both forms: 1813 clears whatever host the record
        // holds, so a deregistration naming another group and one naming no group
        // at all both take the first script's host with them.
        let scenario = "collision-deregister-ignores-host-argument";
        let (mut scene, owner, bot) = collision_scene();
        set_physical(&mut scene, bot, true);
        let first = host_first();
        assert!(
            register_collision(&mut scene, bot, first, owner),
            "{scenario}: the first door"
        );
        check_collision_state(&rows, scenario, "registered_", &mut scene, bot, Some(first));
        assert!(
            deregister_collision(&mut scene, bot, Some(host_intruder()), owner),
            "{scenario}: the other group's door is admitted"
        );
        check_collision_state(&rows, scenario, "other_group_", &mut scene, bot, None);
        assert!(
            register_collision(&mut scene, bot, first, owner),
            "{scenario}: the re-registration"
        );
        assert!(
            deregister_collision(&mut scene, bot, None, owner),
            "{scenario}: the null group's door is admitted"
        );
        check_collision_state(&rows, scenario, "null_group_", &mut scene, bot, None);
    }

    {
        // A deregistration over a bot that never registered is the pin's no-op:
        // the gate admits, 1813 nulls a null and 864–870 finds no handler. The
        // record survives and the bot is still registrable, which is what the
        // third block reads.
        let scenario = "collision-deregister-never-registered";
        let (mut scene, owner, bot) = collision_scene();
        check_gate_flags(&rows, scenario, &mut scene, bot);
        check_collision_state(&rows, scenario, "before_", &mut scene, bot, None);
        assert!(
            deregister_collision(&mut scene, bot, Some(host_intruder()), owner),
            "{scenario}: the owner's door is admitted"
        );
        check_collision_state(&rows, scenario, "after_", &mut scene, bot, None);
        set_physical(&mut scene, bot, true);
        let host = host_first();
        assert!(
            register_collision(&mut scene, bot, host, owner),
            "{scenario}: the registration afterwards"
        );
        check_collision_state(
            &rows,
            scenario,
            "then_registered_",
            &mut scene,
            bot,
            Some(host),
        );
    }

    // ── 276–282: the gate's two refusals and its one admission ───────────────

    {
        // A stranger's group is not stored and the owner's host stands. The door
        // answers false, which the pin's void method does not carry; the fixture
        // witnesses the same refusal through the record.
        let scenario = "collision-register-stranger";
        let (mut scene, owner, bot) = collision_scene();
        set_physical(&mut scene, bot, true);
        let host = host_first();
        assert!(
            register_collision(&mut scene, bot, host, owner),
            "{scenario}: the owner's door is admitted"
        );
        check_collision_state(&rows, scenario, "owner_", &mut scene, bot, Some(host));
        let stranger = stranger_id();
        assert!(
            !register_collision(&mut scene, bot, host_intruder(), stranger),
            "{scenario}: the stranger's door is refused"
        );
        check_collision_state(&rows, scenario, "stranger_", &mut scene, bot, Some(host));
        assert_eq!(
            fixture_flag(&rows, scenario, "caller_is_not_the_owner"),
            stranger != owner,
            "{scenario}: caller_is_not_the_owner"
        );
    }

    {
        // `NPCModule.CheckPermissions`'s private half (`NPCModule.cs` 484) admits
        // a zero caller, as Q630's and Q636's own nil-caller scenarios record:
        // the host is stored and the bridge attached.
        let scenario = "collision-register-nil-caller";
        let (mut scene, _owner, bot) = collision_scene();
        set_physical(&mut scene, bot, true);
        let host = host_first();
        assert!(
            register_collision(&mut scene, bot, host, Uuid::nil()),
            "{scenario}: a nil caller is admitted"
        );
        check_collision_state(&rows, scenario, "nil_caller_", &mut scene, bot, Some(host));
    }

    {
        // `GetBot` (267–274) answers null for an id the session never held, so
        // the gate stops at 279 and no ghost record is built; the real bot keeps
        // the owner's host.
        let scenario = "collision-register-unknown-bot";
        let (mut scene, owner, bot) = collision_scene();
        set_physical(&mut scene, bot, true);
        let host = host_first();
        assert!(
            register_collision(&mut scene, bot, host, owner),
            "{scenario}: the owner's door is admitted"
        );
        let ghost = ghost_id();
        assert!(
            !register_collision(&mut scene, ghost, host_intruder(), owner),
            "{scenario}: an unknown id is refused"
        );
        assert_eq!(
            fixture_flag(&rows, scenario, "ghost_record_absent"),
            bot_state(&mut scene, ghost).is_none(),
            "{scenario}: ghost_record_absent"
        );
        assert_eq!(
            fixture_flag(&rows, scenario, "ghost_is_bot"),
            bot_state(&mut scene, ghost).is_some(),
            "{scenario}: ghost_is_bot"
        );
        assert_eq!(
            fixture_flag(&rows, scenario, "ghost_presence_absent"),
            !scene.presences.contains_key(&ghost),
            "{scenario}: ghost_presence_absent"
        );
        check_collision_state(&rows, scenario, "untouched_", &mut scene, bot, Some(host));
    }

    {
        let scenario = "collision-deregister-stranger";
        let (mut scene, owner, bot) = collision_scene();
        set_physical(&mut scene, bot, true);
        let host = host_first();
        assert!(
            register_collision(&mut scene, bot, host, owner),
            "{scenario}: the owner's door is admitted"
        );
        let stranger = stranger_id();
        assert!(
            !deregister_collision(&mut scene, bot, Some(host_intruder()), stranger),
            "{scenario}: the stranger's door is refused"
        );
        check_collision_state(&rows, scenario, "stranger_", &mut scene, bot, Some(host));
        assert_eq!(
            fixture_flag(&rows, scenario, "caller_is_not_the_owner"),
            stranger != owner,
            "{scenario}: caller_is_not_the_owner"
        );
    }

    {
        // The same admission the register takes, and it clears: a nil caller is
        // the owner for the purpose of both doors.
        let scenario = "collision-deregister-nil-caller";
        let (mut scene, owner, bot) = collision_scene();
        set_physical(&mut scene, bot, true);
        let host = host_first();
        assert!(
            register_collision(&mut scene, bot, host, owner),
            "{scenario}: the owner's door is admitted"
        );
        check_collision_state(&rows, scenario, "owner_", &mut scene, bot, Some(host));
        assert!(
            deregister_collision(&mut scene, bot, Some(host), Uuid::nil()),
            "{scenario}: a nil caller is admitted"
        );
        check_collision_state(&rows, scenario, "nil_caller_", &mut scene, bot, None);
    }

    {
        let scenario = "collision-deregister-unknown-bot";
        let (mut scene, owner, bot) = collision_scene();
        set_physical(&mut scene, bot, true);
        let host = host_first();
        assert!(
            register_collision(&mut scene, bot, host, owner),
            "{scenario}: the owner's door is admitted"
        );
        let ghost = ghost_id();
        assert!(
            !deregister_collision(&mut scene, ghost, Some(host), owner),
            "{scenario}: an unknown id is refused"
        );
        assert_eq!(
            fixture_flag(&rows, scenario, "ghost_record_absent"),
            bot_state(&mut scene, ghost).is_none(),
            "{scenario}: ghost_record_absent"
        );
        check_collision_state(&rows, scenario, "untouched_", &mut scene, bot, Some(host));
    }

    // ── 558–574: the remove join's unsubscribe at 564 ────────────────────────

    {
        // The remove unsubscribes and leaves the host standing, so the block the
        // fixture records under `removed_` describes a record the session no
        // longer holds: `RemoveBot` drops it at 569–570 two statements after the
        // unsubscribe at 564, and the pin's oracle reads its block off the
        // `BotData` reference it holds past the removal. The counterpart is the
        // record the remove hands back, so this drives `Scene::remove_bot` and
        // not the frame door — the door answers the same truth reduced to a bool,
        // and `the_frame_thread_runs_a_whole_bot_life` and the session replay
        // both drive it. Of the block the doubled region's persistence count and
        // the two subscriber counts are on [`skip_reason`]'s list.
        let scenario = "collision-remove-after-register";
        let (mut scene, owner, bot) = collision_scene();
        set_physical(&mut scene, bot, true);
        let host = host_first();
        assert!(
            register_collision(&mut scene, bot, host, owner),
            "{scenario}: the owner's door is admitted"
        );
        check_collision_state(&rows, scenario, "registered_", &mut scene, bot, Some(host));
        let removed = scene.remove_bot(bot, owner);
        assert!(
            removed.is_some(),
            "{scenario}: the owner's remove is admitted"
        );
        check_state_block(
            &rows,
            scenario,
            "removed_",
            &removed.expect("the record the drop took"),
            has_actor(&scene, bot),
            Some(host),
        );
        check_gate_flags(&rows, scenario, &mut scene, bot);
        assert_eq!(
            fixture_flag(&rows, scenario, "record_absent"),
            bot_state(&mut scene, bot).is_none(),
            "{scenario}: record_absent"
        );
        assert_eq!(
            fixture_number(&rows, scenario, "records"),
            scene.bots.ids().len() as i64,
            "{scenario}: records"
        );
    }
}

// ── the two records part ──────────────────────────────────────────────────────

/// **Not recorded**, and the one thing this file drives that no scenario does.
/// The fixture's nineteen scenarios each create one bot under one owner, so
/// `bots` and `npcs` carry the same owner in every one of them and
/// `caller_is_not_the_owner` is answered from [`collision_scene`]'s own owner —
/// which leaves the gate's second check unwitnessed as to **which** record it
/// reads. Restoring `crate::bot::permits(bot, record.owner, caller)` over the
/// session's record leaves all nineteen green, and so does it for `bot.rs`'s
/// two collision tests, which never reach the frame.
///
/// The state is the pin's own and not Ferroan's. `GetBotWithPermission`
/// (`BotManager.cs` 267–282) runs `GetBot` (267–274) and then
/// `NPCModule.CheckPermissions` (451–467 over 482–486), which looks
/// `m_avatars[npcID]` up at 456 and compares the caller against `av.OwnerID` —
/// the **NPC** record's owner — and the two collision doors run that gate at
/// 1803 and 1811. `remove_bot` (558–574, the permission check inline at the
/// same three steps) and the twenty doors behind [`Scene::bot_door_gate`]
/// (`frame.rs` 23543–23548) read the session's record alone, which is the
/// shape the FIX reported and did not widen.
///
/// So the two families answer for the caller the other one refuses, and the
/// table below is what each answers: the current owner and the stale one part
/// the two ways, and a stranger is refused by both because 482–486's fourth
/// clause is the only one a stranger fails.
#[test]
fn the_two_owner_records_part_and_each_family_of_doors_reads_its_own() {
    // (name, caller, the two collision doors, the remove door and its gate).
    let rows = [
        ("the current owner", second_owner_id(), true, false),
        ("the stale owner", owner_id(), false, true),
        ("a stranger", stranger_id(), false, false),
    ];

    // The rig parts them, and both halves are read rather than assumed: the
    // record the collision doors read carries the second owner and the one the
    // remove reads still carries the create's.
    {
        let (scene, _owner, bot) = parted_scene();
        assert_eq!(
            scene.npcs.get(&bot).expect("the NPC record").owner,
            second_owner_id(),
            "the record `CheckPermissions` 456 looks up"
        );
        assert_eq!(
            scene.bots.record(bot).expect("the session's record").owner,
            owner_id(),
            "the record `GetBot` 267–274 answers, and the stale one"
        );
    }

    // 1801–1807: the registration door, and the record it leaves behind.
    for (name, caller, admitted, _) in rows {
        let (mut scene, _owner, bot) = parted_scene();
        set_physical(&mut scene, bot, true);
        let host = host_first();
        assert_eq!(
            register_collision(&mut scene, bot, host, caller),
            admitted,
            "the registration door and {name}"
        );
        assert_eq!(
            collision_host(&mut scene, bot),
            admitted.then_some(host),
            "{name}: the host the door left"
        );
    }

    // 1809–1815: the deregistration door over the same two records, with a host
    // in place first — 1809–1815 compares nothing against the stored host, so
    // the record's fields are the only witness of a refusal.
    for (name, caller, admitted, _) in rows {
        let (mut scene, _owner, bot) = parted_scene();
        set_physical(&mut scene, bot, true);
        let host = host_first();
        assert!(
            register_collision(&mut scene, bot, host, second_owner_id()),
            "{name}: the registration that puts a host in place"
        );
        assert_eq!(
            collision_host(&mut scene, bot),
            Some(host),
            "{name}: the host in place before the door"
        );
        assert_eq!(
            deregister_collision(&mut scene, bot, Some(host), caller),
            admitted,
            "the deregistration door and {name}"
        );
        assert_eq!(
            collision_host(&mut scene, bot),
            if admitted { None } else { Some(host) },
            "{name}: the host the door left"
        );
    }

    // 558–574 and `bot_door_gate`: the opposite way, over the session's record.
    // `remove_bot` inlines the three checks and is the door this file already
    // drives; the gate itself is asserted beside it, because the same three
    // steps are what the twenty doors read and a change to one and not the
    // other would have to be seen here.
    for (name, caller, _, removed) in rows {
        let (mut scene, _owner, bot) = parted_scene();
        assert_eq!(
            scene.bot_door_gate(bot, caller),
            removed,
            "the gate and {name}"
        );
        assert_eq!(
            scene.remove_bot(bot, caller).is_some(),
            removed,
            "the remove door and {name}"
        );
    }
}
