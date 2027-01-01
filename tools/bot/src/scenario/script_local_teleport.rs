// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q893, row P4.G14.1c1: the driver for the two `script-teleport-*` rows.
//!
//! The recording type, its bounded reader and the verdict on a pair live in
//! [`crate::local_teleport`], because both sides of the comparison read that
//! module and a rule written twice is a rule that drifts. What is here is the
//! half that needs a region: log in as the chat account, read where the region
//! put the avatar, ask the object's script twice and write down what came back.
//!
//! Two rows share this driver and the parcel seed each installs is the
//! difference between them. `script-teleport-narrow` runs on
//! `fixtures/regionstore/ban-neighbour.sql`, whose west parcel bans the chat
//! account beside an east neighbour that refuses nobody; `script-teleport-refuse`
//! runs on `fixtures/regionstore/ban-all.sql`, whose one parcel covers all 4096
//! cells and bans the same account, so no cell of the region is left to narrow
//! into. Both install `fixtures/scripted-objects/local-teleport`, whose script
//! calls `osLocalTeleportAgent` on the avatar that spoke to it.
//!
//! The second row runs on the Ferroan region alone, and not because the harness
//! could not run it there. The pinned region puts its own land rule over the
//! spawn position before the avatar is in the region at all, so a seed that bans
//! the account on every parcel refuses the login and the script door never fires;
//! the constant that message is held in, beside the one the `limits` row uses,
//! carries the pin's structure. The run uncovered a divergence of its own -- the
//! pinned region refuses that login and Ferroan admits it -- and the divergence is
//! at the login and not at the door, which Ferroan answers the way the pin's
//! `LocalTeleport` answers it.
//!
//! # This is the real path and not a probe
//!
//! The item's first ask was a way to run the script door on a live region of both
//! servers, and said that if a bot can rez an object whose script calls
//! `osLocalTeleportAgent` then that is the real path and a probe leg is only for
//! when that is impossible. Q895 (row P4.20d3c) built the general way to place
//! scripted objects in a region of either server, and the manager's note of
//! 28 December 2026 named it for this item and said not to build a second way.
//! So no probe leg is added here and none is owed, and the premise that made one
//! necessary -- that the bot carries no LSL -- is recorded as false in
//! `docs/testing/entries/honest-status/076-the-land-rule-and-the-script-door-q511c.md`.
//!
//! # What one leg records
//!
//! Four things, which are the four the item asks for:
//!
//! * the position **before**, which is either the arrival the region posted in
//!   `AgentMovementComplete` or the position the previous leg's own packet
//!   carried,
//! * the position **after**, which is `TeleportLocal`'s own `info.position` and
//!   nothing else. `ScenePresence.LocalTeleport` (`ScenePresence.cs` 1909-2000
//!   at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) writes
//!   `AbsolutePosition = newpos` and then sends that same `newpos` at 1988, so
//!   the packet is the region's statement of where the avatar went and not the
//!   bot's expectation of it,
//! * **whether a local-teleport packet was sent**, which is the same fact read
//!   as an absence: a refusal returns at 1940, before the send gate at 1955, so
//!   nothing arrives inside the leg's bound and the field says `none`,
//! * the **script's answer**, the fixed line the object says after the call
//!   returned.
//!
//! The last of those witnesses that the call ran and is not a report of its
//! outcome, and the reason is in the pin: `LocalTeleport` discards the sentence
//! `TestLandRestrictions` hands it (`out string _` at 1940), so a refusal and a
//! narrowing are silent alike and the script has nothing to say about either.
//!
//! A leg with no packet therefore records `-` for the position after and not a
//! repetition of the position before. Repeating it would be the bot claiming the
//! region confirmed a position it never sent. The witness that the avatar stood
//! still is the absence of the packet inside the bound, beside the answer line
//! that says the call returned.
//!
//! # Why the object stands where it stands
//!
//! Chat is bounded by distance: `WorldCommModule.cs` 103 at Pin10 carries
//! `m_saydistance = 20`, applied strictly at 737, and `ChatModule.cs` 47 carries
//! the same default. The ask travels from the avatar to the object and the answer
//! from the object to the avatar, so both legs need the avatar inside
//! [`crate::scripted_objects::SAY_RANGE`] of it, and the region puts the chat
//! account at `(128, 128, 30)`: `ARRIVE_AT` in `scenario.rs`, the figure the
//! harness itself arrives at and the one the tests below measure from, and the
//! position `script_teleport.rs`'s `HOME_SEED` seeds the same account to. The set
//! stands the object at `[140, 128, 26.5]`, 12 m from the arrival, 10 m from the
//! warm target and 11.51 m from the narrowing the test target produces, so no leg
//! of either row needs the avatar moved by anything other than the door under
//! test. The tests read the object's position, the two targets, the four lines
//! and the flags out of the committed set and the source it names rather than
//! restating them, so a fixture that moved the object or a target reddens in this
//! module and not on the grid.
//!
//! [`run`] measures the arrival rather than assuming it and refuses with both
//! figures named when the object stands outside the range the witness keeps in
//! hand. A silent object 40 m away would otherwise read as a door that did not
//! fire, which is the one wrong answer this row cannot afford: it would look
//! exactly like the region's refusal.
//!
//! # The viewer's own teleport is not the witness
//!
//! Nothing here moves the avatar with a `TeleportLocationRequest`. The witness
//! does, in [`crate::scripted_objects::walk`], and for its own reason: it is
//! repositioning an avatar so a chat line can be heard, and the packet under test
//! is not the packet it sends. Under `ban-all.sql` every cell of the region is
//! banned, so a viewer-side teleport is itself subject to the land rule under
//! test, and using one to set up that test would let the region's refusal of the
//! setup read as the region's answer to the door.

use std::path::Path;
use std::time::{Duration, Instant};

use glam::Vec3;

use crate::local_teleport::{Leg, Recording, point};
use crate::session::Session;
use crate::world;

use super::{Harness, STEP, enter, leave};

/// The warm ask: a target inside the free east parcel of `ban-neighbour.sql`. It
/// is the control that says the door moves an avatar at all, and the same call is
/// refused under `ban-all.sql`, which is what makes that row's refusal a fact
/// about the land rule and not about a script that never fired.
pub const ASK_WARM: &str = "ferroan local-teleport warm";

/// The tested ask: a target deep inside the banned west parcel, or -- under
/// `ban-all.sql` -- inside the one parcel that refuses every cell of the region.
pub const ASK_TEST: &str = "ferroan local-teleport test";

/// The two fixed lines the object says after each call returned. The set's script
/// carries the same strings
/// (`fixtures/scripted-objects/local-teleport/teleport.lsl`), and the tie between
/// the two is read and not recalled: the tests below parse the committed source
/// and require all four of the scenario's lines to be the source's own, and
/// `xtask/src/scripted_objects.rs` holds the set's `witness` line against it
/// separately, refusing a set whose source does not carry it.
pub const ANSWER_WARM: &str = "ferroan local-teleport asked warm 150 128 30 2";
pub const ANSWER_TEST: &str = "ferroan local-teleport asked test 40 128 30 2";

/// How long a leg runs, in milliseconds, beside the `Duration` below so that
/// [`LEG_BUDGET`] can be the sum of the two in a `const`.
const LEG_MILLIS: u64 = 15_000;

/// How long a leg runs. The witness's `LAND` is the same 15 s for a wait it also
/// has to walk to; this object needs no walking, so the figure is kept and the
/// reason it is not smaller is that a bound too small reports a region that is
/// slow as a region that is wrong.
const LEG: Duration = Duration::from_millis(LEG_MILLIS);

/// How long the arrival is given. `script_teleport.rs`'s `SETTLE` is the same
/// 15 s for the same wait on the same packet; the witness's `ARRIVAL` is 10 s.
const ARRIVAL: Duration = Duration::from_secs(15);

/// How much of [`crate::scripted_objects::SAY_RANGE`] this scenario keeps in
/// hand. The witness's `SLACK` is 2.0 m and its own gate is `SAY_RANGE - SLACK`;
/// the same figure is used here so that an object at the edge of range is refused
/// by both halves on the same number rather than by one of them a metre early.
const SLACK: f32 = 2.0;

/// How long a leg runs on after the answer line, in milliseconds, beside the
/// `Duration` below so that [`LEG_BUDGET`] can be the sum of the two in a `const`.
const SETTLE_AFTER_ANSWER_MILLIS: u64 = 1_500;

/// How long a leg runs on after the answer line, for a packet the region sends
/// behind it. One `TeleportLocal` is one packet on one circuit and 1.5 s is
/// fifteen drive steps, which is the region's frame loop its turn at least once.
const SETTLE_AFTER_ANSWER: Duration = Duration::from_millis(SETTLE_AFTER_ANSWER_MILLIS);

/// The longest one leg may run: its own [`LEG`] and the one extension the first
/// answer line buys. [`Window`] cannot be pushed past it by any inbound packet,
/// which is the property this constant names and the one a region that keeps
/// relaying the answer line would otherwise break.
const LEG_BUDGET: Duration = Duration::from_millis(LEG_MILLIS + SETTLE_AFTER_ANSWER_MILLIS);

/// One leg's wait window, and the reason its end is an instant and not a promise
/// renewed by whatever arrives.
///
/// The ask gets [`LEG`]. The first answer line buys [`SETTLE_AFTER_ANSWER`] more,
/// for the packet the region may send behind it, and that is the only extension
/// this window has: a second, a third or a hundredth matching line is heard and
/// recorded and renews nothing, and the one renewal is clamped to [`LEG_BUDGET`]
/// besides, so the leg has an absolute end whatever arrives.
///
/// Re-arming on every match instead would leave the leg with no absolute end. The
/// ask is a channel-0 chat the object listens for and the region relays, so a
/// region that keeps saying that line -- relaying it back, or a script that loops
/// on it -- would hold the drive loop alive past [`LEG`] and past
/// [`SETTLE_AFTER_ANSWER`] for as long as it kept saying it. Every other wait in
/// this harness ends on an instant and so does this one: the witness's
/// `ARRIVAL + FIRST + N x (LAND + VISIT) + LAND`, [`arrival`]'s [`ARRIVAL`], and
/// `script_teleport.rs`'s own `SETTLE`, which never re-arms.
struct Window {
    /// The instant the ask went out, and the one the budget is measured from.
    opened: Instant,
    /// The instant the drive loop stops at, once renewed by the first answer.
    settle: Instant,
    /// Whether the one renewal has been spent.
    spent: bool,
}

impl Window {
    /// A window opened by an ask sent at `now`.
    fn new(now: Instant) -> Self {
        Self {
            opened: now,
            settle: now + LEG,
            spent: false,
        }
    }

    /// The object's answer line arrived at `now`. The first one renews the window
    /// once; every later one renews nothing.
    fn answer(&mut self, now: Instant) {
        if self.spent {
            return;
        }
        self.spent = true;
        // Clamped to the budget as well as spent once, so that the absolute end is
        // a property of the window and not of the order the two rules happen to be
        // written in: no renewal, whoever adds one later, can reach past it.
        self.settle = std::cmp::min(now + SETTLE_AFTER_ANSWER, self.opened + LEG_BUDGET);
    }

    /// Whether the window has run out.
    fn expired(&self, now: Instant) -> bool {
        now >= self.settle
    }
}

/// One leg of [`run`]: send the ask from wherever the avatar stands, then drive
/// the session until the answer has arrived or the bound passes, keeping every
/// `TeleportLocal` the window holds.
///
/// The packet is collected for the whole window and the window runs on for
/// [`SETTLE_AFTER_ANSWER`] past the answer line, because the call is synchronous
/// inside the script event: the region has usually sent the packet before the
/// object's `llSay` reaches the bot, but a region that sends it behind the line
/// would still be inside the window, and a wait that stopped at the answer would
/// collect nothing and record a door that fired as a door that did not. That
/// extension is spent once, at the first answer line, and [`LEG_BUDGET`] is the
/// longest the leg can run: see [`Window`].
async fn leg(
    session: &mut Session,
    name: &'static str,
    ask: &str,
    answer: &str,
    object: uuid::Uuid,
    before: Vec3,
) -> Result<Leg, String> {
    let mut request = world::say(session.agent(), ask);
    request.chat_data.channel = 0;
    session
        .send(&request, true)
        .await
        .map_err(|error| error.to_string())?;
    let mut landed: Option<Vec3> = None;
    let mut heard: Option<String> = None;
    let mut failed: Option<String> = None;
    let mut window = Window::new(Instant::now());
    while !window.expired(Instant::now()) {
        session
            .drive(STEP)
            .await
            .map_err(|error| error.to_string())?;
        while let Some(packet) = session.poll_inbox() {
            if let Some(position) = world::teleport_landed(&packet) {
                landed = Some(position);
            }
            failed = world::teleport_failure(&packet).or(failed);
            if let Some((_, source, chat_type, message)) = world::chat_heard(&packet)
                && chat_type == world::CHAT_SAY
                && source == object
                && message == answer
            {
                heard = Some(message);
                window.answer(Instant::now());
            }
        }
    }
    if let Some(reason) = failed {
        return Err(format!(
            "the {name} leg came back with a TeleportFailed, {reason:?}, which this door does not \
             send: ScenePresence.LocalTeleport (ScenePresence.cs 1909-2000 at Pin10) returns at \
             1940 on a refusal without one"
        ));
    }
    Ok(Leg {
        name,
        before: [before.x, before.y, before.z],
        after: landed.map(|landed| [landed.x, landed.y, landed.z]),
        packet: landed.is_some(),
        answer: heard,
    })
}

/// The two rows and the scenario this driver serves.
pub async fn run(name: &str, http: &reqwest::Client, harness: &Harness) -> Result<String, String> {
    let witnesses = &harness.scripted_witnesses;
    if witnesses.len() != 1 {
        return Err(format!(
            "{name} needs the one object of fixtures/scripted-objects/local-teleport and the \
             harness carries {} witness entries: run it with --scripted local-teleport",
            witnesses.len()
        ));
    }
    let expected = &witnesses[0];
    let object_position = Vec3::from(expected.position);
    let (mut session, _login) = enter(http, harness, &harness.chat, "last").await?;
    let arrived = match arrival(&mut session).await {
        Ok(position) => position,
        Err(error) => {
            let _ = leave(harness, &mut session, &harness.chat).await;
            return Err(error);
        }
    };
    let gate = crate::scripted_objects::SAY_RANGE - SLACK;
    let distance = (arrived - object_position).truncate().length();
    if distance > gate {
        let _ = leave(harness, &mut session, &harness.chat).await;
        return Err(format!(
            "{name}: the region put the avatar {distance:.1} m from the object at {}, which is \
             outside the pin's [Chat] say_distance of {} m less the {} m this scenario keeps in \
             hand, so neither the ask nor the answer could reach it and a silent object would \
             read as a door that refused; the arrival was {:.3},{:.3},{:.3}",
            point(object_position.into()),
            crate::scripted_objects::SAY_RANGE,
            SLACK,
            arrived.x,
            arrived.y,
            arrived.z
        ));
    }
    let mut before = arrived;
    let mut legs = Vec::new();
    for (leg_name, ask, answer) in [
        ("warm", ASK_WARM, ANSWER_WARM),
        ("test", ASK_TEST, ANSWER_TEST),
    ] {
        // Logged out on the way past, as the arrival and the gate above are. A leg
        // that fails on a send, a drive or a `TeleportFailed` inside its window
        // would otherwise return with the agent still connected, and the region
        // stores where an agent stood when its connection closed and begins a
        // following `enter(…, "last")` -- the form this scenario uses -- there, so a
        // stranded session is a figure the next run inherits and a logout that
        // would have failed is never reported.
        let asked = match leg(&mut session, leg_name, ask, answer, expected.object, before).await {
            Ok(asked) => asked,
            Err(error) => {
                let _ = leave(harness, &mut session, &harness.chat).await;
                return Err(error);
            }
        };
        if let Some(landed) = asked.after {
            before = Vec3::from(landed);
        }
        legs.push(asked);
    }
    let logged_out = leave(harness, &mut session, &harness.chat).await;
    // Counted before the recording takes the legs, so the run's own line and the
    // file it wrote are read off one measurement and not off two.
    let heard = legs.iter().filter(|leg| leg.answer.is_some()).count();
    let sent = legs.iter().filter(|leg| leg.packet).count();
    let legs_asked = legs.len();
    let path = crate::local_teleport::recording_path(&harness.region_log);
    // Held until after the write below, so the evidence outlives the refusal, and
    // until after `logged_out?`, so a leave that failed is reported as the first
    // thing wrong with the run.
    let silence = refuse_silence(name, &legs, legs_asked, &path);
    let recording = Recording {
        case: name.to_string(),
        side: if harness.home_ferroan {
            "ferroan"
        } else {
            "csharp"
        }
        .to_string(),
        region: harness.region_id.to_string(),
        object: expected.object.to_string(),
        position: expected.position,
        legs,
    };
    std::fs::write(&path, recording.render())
        .map_err(|error| format!("could not write {}: {error}", path.display()))?;
    logged_out?;
    silence?;
    Ok(format!(
        "{name}: pass ({legs_asked} legs asked, {heard} answer lines heard, {sent} \
         local-teleport packets sent, the recording is at {})",
        path.display()
    ))
}

/// The legs whose script said nothing, and the refusal they raise.
///
/// A leg that heard no answer witnessed nothing, and the comparison is a function
/// of the pair, so two sides that both missed the same answer would agree about an
/// object that never spoke. A silent leg is therefore an error and not a note
/// appended to a pass, and the error names every leg that was silent, so a reader
/// can tell an object that never spoke from an object that spoke once.
///
/// Pure over the legs and not inline in [`run`], which needs a live harness and a
/// session: a guard only reachable from a grid is a guard no test can delete
/// without going red, and this one is the whole difference between a run that
/// witnessed the door and a run that witnessed silence on both sides.
fn refuse_silence(name: &str, legs: &[Leg], asked: usize, path: &Path) -> Result<(), String> {
    let silent: Vec<&str> = legs
        .iter()
        .filter(|leg| leg.answer.is_none())
        .map(|leg| leg.name)
        .collect();
    if silent.is_empty() {
        return Ok(());
    }
    Err(format!(
        "{name}: {} of {} legs asked and heard no answer ({}), so the object's script never \
         replied and nothing was witnessed about the door; the region recorded what it saw \
         at {}",
        silent.len(),
        asked,
        silent.join(", "),
        path.display()
    ))
}

/// The position the region put the avatar at, from the `AgentMovementComplete`
/// every login posts. `script_teleport.rs`'s settle loop waits on the same packet
/// for the same reason and the witness's `arrival` reads it the same way.
async fn arrival(session: &mut Session) -> Result<Vec3, String> {
    let deadline = Instant::now() + ARRIVAL;
    let mut position = None;
    while position.is_none() && Instant::now() < deadline {
        session
            .drive(STEP)
            .await
            .map_err(|error| error.to_string())?;
        while let Some(packet) = session.poll_inbox() {
            position = world::movement_position(&packet).or(position);
        }
    }
    position.ok_or_else(|| {
        "the scenario logged in and the region sent no AgentMovementComplete, so there is no \
         position before the first ask"
            .to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A cell of the region's land grid, in metres: `Constants.LandUnit`
    /// (`Constants.cs` 56 at Pin10 `7dbaf74dd6`). `LandObject.cs` puts a
    /// parcel's edge at `x * LandUnit` (1238-1239) and its centre at
    /// `x * LandUnit + LandUnit / 2` (1276-1278), so every figure below that
    /// counts cells counts 4 m cells.
    const CELL: f32 = 4.0;

    /// The boundary `ban-neighbour.sql` splits the region on: cell 32, which
    /// `LandObject.ConvertBytesToLandBitmap` (`LandObject.cs` 1651-1710) puts
    /// at 128 metres. Every cell west of it is the banned parcel, every cell
    /// east of it the free one the narrowing lands in. Nothing in the tree
    /// decodes the seed's own bitmaps, so the figure is the pin's and is named
    /// here once for the tests that stand on it.
    const PARCEL_EDGE: f32 = 128.0;

    /// The committed set the two rows install, read off the tree and not
    /// recalled: `set.json` carries the object's position and the name of the
    /// source beside it, and that source carries the two targets, the four
    /// lines and the flags.
    ///
    /// Every figure the geometry tests take from the set comes from these two
    /// files, so a fixture that moved the object or a target reddens here and
    /// not on the grid, where [`run`]'s range gate would meet it and refuse a
    /// run that reads like a door which did not fire.
    struct Committed {
        position: Vec3,
        warm_at: Vec3,
        test_at: Vec3,
        flags: i64,
        warm: String,
        test: String,
        answer_warm: String,
        answer_test: String,
    }

    /// The set's folder, named from this crate's own folder the way the bot's
    /// other fixture readers name theirs (`login_tests.rs`, `caps_tests.rs`).
    fn set_folder() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/scripted-objects/local-teleport")
    }

    /// The committed set, both of its files read.
    fn committed_set() -> Committed {
        let folder = set_folder();
        let json_path = folder.join("set.json");
        let json = std::fs::read_to_string(&json_path)
            .unwrap_or_else(|error| panic!("read {}: {error}", json_path.display()));
        let root: serde_json::Value = serde_json::from_str(&json)
            .unwrap_or_else(|error| panic!("parse {}: {error}", json_path.display()));
        let objects = root
            .get("objects")
            .and_then(serde_json::Value::as_array)
            .unwrap_or_else(|| panic!("{} carries no objects array", json_path.display()));
        assert_eq!(
            objects.len(),
            1,
            "{} carries {} objects and `run` needs the one of `local-teleport`",
            json_path.display(),
            objects.len()
        );
        let object = &objects[0];
        let position = vector(
            object
                .get("position")
                .unwrap_or_else(|| panic!("{} names no position", json_path.display())),
            "set.json objects[0].position",
        );
        let scripts = object
            .get("scripts")
            .and_then(serde_json::Value::as_array)
            .unwrap_or_else(|| panic!("{} names no scripts array", json_path.display()));
        assert_eq!(
            scripts.len(),
            1,
            "{} carries {} scripts and the object has one",
            json_path.display(),
            scripts.len()
        );
        let source = scripts[0]
            .get("source")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_else(|| {
                panic!("{} names no source for its one script", json_path.display())
            });
        // The loader's own rule for this field -- `xtask/src/scripted_objects.rs`
        // refuses a source that is a path, on either separator -- kept here so a
        // name cannot carry this reader out of the set's folder.
        assert!(
            source.ends_with(".lsl") && !source.contains('/') && !source.contains('\\'),
            "{source:?} is not a bare .lsl file name beside set.json"
        );
        let source_path = folder.join(source);
        let text = std::fs::read_to_string(&source_path)
            .unwrap_or_else(|error| panic!("read {}: {error}", source_path.display()));
        Committed {
            position,
            warm_at: declared_vector(&text, "WARM_AT"),
            test_at: declared_vector(&text, "TEST_AT"),
            flags: declared_integer(&text, "FLAGS"),
            warm: declared_string(&text, "WARM"),
            test: declared_string(&text, "TEST"),
            answer_warm: declared_string(&text, "ANSWER_WARM"),
            answer_test: declared_string(&text, "ANSWER_TEST"),
        }
    }

    /// A `[x, y, z]` of three numbers, as `set.json` carries a position.
    fn vector(value: &serde_json::Value, where_: &str) -> Vec3 {
        let parts = value
            .as_array()
            .unwrap_or_else(|| panic!("{where_} is not an array"));
        let numbers: Vec<f32> = parts
            .iter()
            .map(|part| {
                part.as_f64()
                    .unwrap_or_else(|| panic!("{where_} carries a component that is not a number"))
                    as f32
            })
            .collect();
        let [x, y, z]: [f32; 3] = numbers.try_into().unwrap_or_else(|numbers: Vec<f32>| {
            panic!(
                "{where_} carries {} components and not three",
                numbers.len()
            )
        });
        Vec3::new(x, y, z)
    }

    /// The right-hand side of one `kind name = …;` declaration of the committed
    /// source. Comment lines are skipped, and the declaration is required to
    /// appear exactly once, so a source that dropped or duplicated one fails
    /// here with its own name in the message rather than reading a line out of
    /// the comment above it.
    fn declared(source: &str, kind: &str, name: &str) -> String {
        let head = format!("{kind} {name} = ");
        let hits: Vec<String> = source
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .filter_map(|line| line.trim_start().strip_prefix(head.as_str()))
            .map(|rest| rest.trim().trim_end_matches(';').trim().to_string())
            .collect();
        match hits.as_slice() {
            [one] => one.clone(),
            other => panic!(
                "{} declarations of `{head}…` in the committed source and one is expected: \
                 {other:?}",
                other.len()
            ),
        }
    }

    /// A `vector NAME = <x, y, z>;` declaration.
    fn declared_vector(source: &str, name: &str) -> Vec3 {
        let text = declared(source, "vector", name);
        let inner = text
            .strip_prefix('<')
            .and_then(|rest| rest.strip_suffix('>'))
            .unwrap_or_else(|| {
                panic!("{name} is declared {text:?}, which is not a <x, y, z> vector")
            });
        let numbers: Vec<f32> = inner
            .split(',')
            .map(|part| {
                part.trim().parse::<f32>().unwrap_or_else(|error| {
                    panic!("{name} carries {part:?}, which is not a number: {error}")
                })
            })
            .collect();
        let [x, y, z]: [f32; 3] = numbers.try_into().unwrap_or_else(|numbers: Vec<f32>| {
            panic!("{name} carries {} components and not three", numbers.len())
        });
        Vec3::new(x, y, z)
    }

    /// A `string NAME = "…";` declaration.
    fn declared_string(source: &str, name: &str) -> String {
        let text = declared(source, "string", name);
        text.strip_prefix('"')
            .and_then(|rest| rest.strip_suffix('"'))
            .map(str::to_string)
            .unwrap_or_else(|| panic!("{name} is declared {text:?}, which is not a quoted string"))
    }

    /// An `integer NAME = n;` declaration.
    fn declared_integer(source: &str, name: &str) -> i64 {
        let text = declared(source, "integer", name);
        text.parse::<i64>().unwrap_or_else(|error| {
            panic!("{name} is declared {text:?}, which is not an integer: {error}")
        })
    }

    /// A component the way the source's own answer line spells it: `150.0` is
    /// `150`, and a component carrying a fraction keeps the fraction.
    fn figure(value: f32) -> String {
        if value.fract() == 0.0 {
            format!("{}", value as i64)
        } else {
            format!("{value}")
        }
    }

    /// Where the narrowing lands: half a metre off the parcel edge on both
    /// axes, at the height the region put the avatar at. The half metre is the
    /// pin's and not measured here, and the test below says where it comes from.
    fn narrowed_landing() -> Vec3 {
        Vec3::new(
            PARCEL_EDGE + 0.5,
            PARCEL_EDGE + 0.5,
            crate::scenario::ARRIVE_AT.z,
        )
    }

    /// The four strings the leg matches on are four different strings, and none
    /// of them is the harness's own witness ask. `scripted_objects::ASK` is
    /// "ferroan scripted ask", so the witness's line cannot answer a leg and a
    /// leg cannot stand in for a witness.
    #[test]
    fn the_strings_are_distinct_and_neither_ask_is_the_witness_ask() {
        let all = [
            ASK_WARM,
            ASK_TEST,
            ANSWER_WARM,
            ANSWER_TEST,
            crate::scripted_objects::ASK,
        ];
        for (index, first) in all.iter().enumerate() {
            for second in &all[index + 1..] {
                assert_ne!(first, second, "two of the five lines are the same");
            }
        }
        // What each answer line ends with -- the target the source asks for and
        // the flags it carries -- is held by
        // `the_four_lines_and_the_two_targets_are_the_committed_sets_own` below,
        // read off the fixture and not restated here.
    }

    /// The four lines the leg matches on and the two targets it asks for are the
    /// committed set's own, read out of `set.json` and the source it names and
    /// not recalled.
    ///
    /// A leg matches on the ask and on the answer, both as exact strings, so a
    /// fixture that renamed either line or moved a target would leave the
    /// scenario asking a question the object no longer answers: nothing comes
    /// back, [`refuse_silence`] reports the leg, and what a reader is told is a
    /// door that did not fire -- the one wrong answer this row cannot afford,
    /// because it is indistinguishable from the region's refusal. Each answer
    /// line's tail is held against the target and the flags the same source
    /// declares, so the fixture's two claims about itself are compared as well,
    /// and the flags are the pin's `OS_LTPAG_USELOOKAT` 0x2
    /// (`LSL_Constants.cs` 1008), so a run whose region turned the look rather
    /// than moved the position is still a run that ran the call.
    #[test]
    fn the_four_lines_and_the_two_targets_are_the_committed_sets_own() {
        let set = committed_set();
        assert_eq!(ASK_WARM, set.warm);
        assert_eq!(ASK_TEST, set.test);
        assert_eq!(ANSWER_WARM, set.answer_warm);
        assert_eq!(ANSWER_TEST, set.answer_test);
        assert_eq!(
            set.flags, 2,
            "the source's flags are not OS_LTPAG_USELOOKAT alone (LSL_Constants.cs 1008)"
        );
        let tail = |target: Vec3| {
            format!(
                "{} {} {} {}",
                figure(target.x),
                figure(target.y),
                figure(target.z),
                set.flags
            )
        };
        assert!(
            ANSWER_WARM.ends_with(&tail(set.warm_at)),
            "{ANSWER_WARM} does not end with the {} its own source declares \
             WARM_AT as",
            tail(set.warm_at)
        );
        assert!(
            ANSWER_TEST.ends_with(&tail(set.test_at)),
            "{ANSWER_TEST} does not end with the {} its own source declares \
             TEST_AT as",
            tail(set.test_at)
        );
    }

    /// The two asks stand where this row's geometry says they do, read from the
    /// committed source and not restated: the warm one inside the free east
    /// parcel of `ban-neighbour.sql`, whose cells run `x >= 32` and so
    /// `x >= 128` metres, and the test one deep inside the banned west parcel,
    /// whose cells run `x < 32`. A target that moved across the boundary would
    /// turn the narrowing into a straight move and the row would pass while
    /// measuring nothing, and because both are read from the fixture such a
    /// move reddens here.
    #[test]
    fn the_two_targets_stand_on_the_far_either_side_of_the_boundary() {
        let set = committed_set();
        let warm = set.warm_at;
        let test = set.test_at;
        assert!(
            warm.x >= PARCEL_EDGE,
            "the warm target is in the banned half"
        );
        assert!(test.x < PARCEL_EDGE, "the test target is in the free half");
        // Deep enough that the narrowing and not the clamp at `Scene.cs`
        // 4595-4603 decides where the avatar lands: the clamp is half a metre,
        // and a cell is `Constants.LandUnit` 4 m (`Constants.cs` 56), so the
        // target the source declares at x = 40 stands ten cells from the
        // region's west edge and twenty-two cells -- 88 m -- inside the
        // boundary at cell 32, whose parcel edge `LandObject.cs` 1238-1239 puts
        // at 128 m and whose centre 1276-1278 puts at 130.
        let inside = (PARCEL_EDGE - test.x) / CELL;
        assert_eq!(
            inside, 22.0,
            "the test target is not twenty-two cells inside the boundary"
        );
        assert!(
            inside * CELL > 40.0,
            "the half-metre clamp at Scene.cs 4595-4603 could decide where the avatar lands"
        );
    }

    /// The three distances this row's geometry depends on stay inside the gate
    /// the driver applies. The object is the committed set's own position and
    /// the warm target the source's own `WARM_AT`; the arrival is the harness's
    /// `ARRIVE_AT` in `scenario.rs` and the narrowing the half metre off the
    /// parcel edge the pin produces. 12 m is the object from the arrival, 10 m
    /// the warm target from the object, 11.51 m the narrowing from it; the gate
    /// is `SAY_RANGE - SLACK`, 18 m. A fixture that moved the object further out
    /// reddens here and not on the grid, where the same gate would refuse the
    /// run.
    #[test]
    fn the_geometry_stays_inside_the_range_gate() {
        let gate = crate::scripted_objects::SAY_RANGE - SLACK;
        let set = committed_set();
        for (name, here, target) in [
            (
                "arrival to object",
                crate::scenario::ARRIVE_AT,
                set.position,
            ),
            ("warm to object", set.warm_at, set.position),
            ("narrowed to object", narrowed_landing(), set.position),
        ] {
            let distance = (here - target).truncate().length();
            assert!(
                distance <= gate,
                "{name} is {distance:.2} m, outside the {gate} m gate"
            );
        }
    }

    /// The narrowing this row expects, derived from the pin's own figure rather
    /// than measured here: `ban-neighbour.sql`'s free east parcel's first cell is
    /// cell 32, which `LandObject.ConvertBytesToLandBitmap` (`LandObject.cs`
    /// 1651-1710) puts at 128 metres and whose centre is 130, and the recording
    /// format's own precedent -- `fixtures/land-restriction/land-restriction.txt`
    /// row 68, a `50 128` start landing on `100.5 128.5` -- is a half-metre off
    /// the parcel edge the march first holds. So the test leg lands at
    /// `128.5 128.5`, and a region that lands it anywhere else in the free parcel
    /// has a different narrowing rule and the comparison says so. The distance is
    /// measured to the object the committed set names, read out of `set.json` by
    /// the same reader the tests above use.
    #[test]
    fn the_expected_narrowing_is_a_half_metre_off_the_parcel_edge() {
        let edge = PARCEL_EDGE;
        let landing = edge + 0.5;
        assert_eq!(landing, 128.5);
        // Inside the free parcel and inside the range the object is heard from.
        assert!(landing >= edge);
        assert!(landing < 256.0);
        let set = committed_set();
        let gate = crate::scripted_objects::SAY_RANGE - SLACK;
        let distance = (narrowed_landing() - set.position).truncate().length();
        assert!(
            distance <= gate,
            "the narrowing is {distance:.2} m from the object, outside the {gate} m gate"
        );
    }

    /// A leg that heard no answer is an error and not a note appended to a pass,
    /// and the error names every leg that was silent and no leg that answered: the
    /// comparison is a function of the pair, so two sides that both missed the same
    /// answer would agree about an object that never spoke, and a note on a pass is
    /// how that agreement would reach a reader as a green. The pair whose legs both
    /// answered is not an error, which is the half that keeps the guard from
    /// reddening a run that witnessed the door.
    #[test]
    fn a_silent_leg_is_an_error_naming_it_and_an_answered_pair_is_not() {
        let leg = |name: &'static str, answer: Option<&str>| Leg {
            name,
            before: [128.0, 128.0, 26.0],
            after: None,
            packet: false,
            answer: answer.map(str::to_string),
        };
        let path = Path::new("/somewhere/region.local-teleport");
        let legs = crate::local_teleport::LEGS;
        let answered = [
            leg(legs[0], Some(ANSWER_WARM)),
            leg(legs[1], Some(ANSWER_TEST)),
        ];
        assert!(refuse_silence("script-teleport-narrow", &answered, 2, path).is_ok());

        for silent in [0usize, 1] {
            let mut pair = answered.clone();
            pair[silent].answer = None;
            let error = refuse_silence("script-teleport-narrow", &pair, 2, path)
                .expect_err("a silent leg is an error and not a note on a pass");
            assert!(error.contains("1 of 2 legs asked"), "{error}");
            assert!(error.contains(&format!("({})", legs[silent])), "{error}");
            // The leg that did answer is not named as silent, and the recording's
            // path is in the error, so the evidence outlives the refusal.
            assert!(
                !error.contains(&format!("({})", legs[1 - silent])),
                "{error}"
            );
            assert!(error.contains("region.local-teleport"), "{error}");
        }

        let both = [leg(legs[0], None), leg(legs[1], None)];
        let error = refuse_silence("script-teleport-refuse", &both, 2, path)
            .expect_err("two silent legs are one error and not two");
        assert!(error.contains("2 of 2 legs asked"), "{error}");
        assert!(
            error.contains(&format!("({}, {})", legs[0], legs[1])),
            "{error}"
        );
    }

    /// The leg's wait ends on an instant, and a region that keeps saying the answer
    /// line cannot hold the drive loop past [`LEG_BUDGET`].
    ///
    /// The first answer renews the window once, because the packet the region may
    /// send behind the line is the whole reason the window exists. Every later
    /// answer renews nothing, so traffic cannot push the deadline out: re-arming on
    /// every match would leave a leg with no absolute end at all, and the ask is a
    /// channel-0 chat the object listens for and the region relays. Every other
    /// wait in this harness ends on an instant and so does this one.
    #[test]
    fn a_storm_of_answer_lines_cannot_push_a_leg_past_its_budget() {
        let started = Instant::now();

        // With no answer at all the leg runs its own bound and not one step further.
        let quiet = Window::new(started);
        assert!(!quiet.expired(started + LEG - Duration::from_millis(1)));
        assert!(quiet.expired(started + LEG));

        // One answer late in the leg buys the packet behind it and no more.
        let mut late = Window::new(started);
        late.answer(started + LEG);
        assert!(
            !late.expired(started + LEG + SETTLE_AFTER_ANSWER - Duration::from_millis(1)),
            "the first answer did not buy the packet's window"
        );
        assert!(
            late.expired(started + LEG + SETTLE_AFTER_ANSWER),
            "the packet's window ran past the answer that bought it"
        );

        // A second answer renews nothing, and the deadline is the first one's.
        let mut twice = Window::new(started);
        twice.answer(started + Duration::from_secs(1));
        let renewed = twice.settle;
        assert_eq!(
            renewed,
            started + Duration::from_secs(1) + SETTLE_AFTER_ANSWER,
            "the first answer did not set the window to the answer plus the settle"
        );
        twice.answer(started + Duration::from_secs(10));
        assert_eq!(
            twice.settle, renewed,
            "a second answer renews the window, which is the unbounded wait"
        );

        // The storm: a matching line every drive step until the loop ends, which
        // under a window that re-armed on every match it never would. The loop is
        // the driver's own shape over a synthetic stream, and the guard below is
        // what turns "it never ended" into a failure rather than a hang.
        let mut storm = Window::new(started);
        let mut now = started;
        let mut driven = 0u32;
        while !storm.expired(now) {
            storm.answer(now);
            now += STEP;
            driven += 1;
            assert!(
                storm.settle <= started + LEG_BUDGET,
                "the window ran to {:?} into the leg, past the {:?} budget no storm of \
                 answers can exceed",
                storm.settle.duration_since(started),
                LEG_BUDGET
            );
            assert!(driven < 1000, "the drive loop never ended on its own");
        }
        assert!(
            driven > 0,
            "the loop ended without driving the session once"
        );
    }
}
