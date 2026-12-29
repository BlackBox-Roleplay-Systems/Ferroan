// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Two temporary objects and a second viewer on one region (Q892, P2.8k1).
//!
//! The estate owner rezzes two boxes, marks both temporary with the viewer's
//! `ObjectFlagUpdate`, and takes the flag off the second again. The pin stamps
//! a deadline only when the bit goes on (`SceneObjectPart.AddFlag`,
//! `SceneObjectPart.cs` 2158-2170 at Pin10 `7dbaf74dd6`) and `RemFlag` writes
//! nothing to it (3207-3210), so `Scene.CleanTempObjects` (`Scene.cs`
//! 6010-6029, gated every 180 frames at 1857) offers the first and passes the
//! second. The delete reaches every open presence
//! (`SceneObjectGroup.DeleteGroupFromScene` 3044, 3046), so the second viewer
//! records a kill of its own.
//!
//! What the two circuits showed is written beside the region's own log as
//! `home/region.temp-objects.txt`, one row per viewer per object. `kill_ms`
//! counts from the `Instant` taken as that object's temporary bit was turned
//! on — a later clear does not move it — to the `Instant` the first
//! `KillObject` arrived on that circuit. The arrival is carried with the
//! packet through the inbox, and not sampled when the scan happens to run, so
//! the figure witnesses the wire and not the scheduler.
//! Both circuits are driven by this one task, so the two viewers' figures
//! share an anchor.
//!
//! The scenario asserts only what a viewer can see. `xtask/src/temp_objects.rs`
//! judges that file against the pin's own window and the UDP capture, and
//! publishes the judgement — no elapsed figure, no local id and no uuid, so
//! the two legs can be compared at all.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use glam::Vec3;
use uuid::Uuid;

use super::{Harness, leave};
use crate::session::Session;
use crate::world::{self, SeenObject};

const STEP: Duration = Duration::from_millis(100);
const FIRST_AT: Vec3 = Vec3::new(126.0, 130.0, 22.0);
const SECOND_AT: Vec3 = Vec3::new(130.0, 130.0, 22.0);
const BOX_SCALE: [f32; 3] = [0.5, 0.5, 0.5];
/// `AddNewPrim` adds half of its hard-coded 0.5 m scale to `RayEnd.Z`
/// (`Scene.cs` 2667-2706), so a box rezzed at Z lands a quarter-metre above it.
const FIRST_LANDED: [f32; 3] = [126.0, 130.0, 22.25];
const SECOND_LANDED: [f32; 3] = [130.0, 130.0, 22.25];
/// One step's budget for a reply that is not a sweep.
const WAIT: Duration = Duration::from_secs(15);
/// `ResetExpire`'s span plus one sweep interval and a margin: the deadline is
/// exactly 60 s (`SceneObjectPart.cs` 2153-2156) and the sweep runs every 180
/// frames (`Scene.cs` 391, 1857) at the shipped `FrameTime` 0.0909
/// (`RegionServerDefaults.ini` 204), which is 16.362 s, so 76.362 s is the last
/// moment a kill can arrive. The 9.638 s left over to 86 covers a slow frame
/// and the thread-pool hand-off at 1859-1861.
const SWEEP_WAIT: Duration = Duration::from_secs(86);
/// How long the second box stays watched after the first one's kill. This is a
/// falsification window, not a sweep count: the box is already known to have
/// survived the sweep that killed the first one, because that sweep walks every
/// entity in the region (`Scene.cs` 6013-6014) and passes this box at the root's
/// `PrimFlags.TemporaryOnRez` test (6022) being off, and the tail's
/// job is to give `second_survived_on_every_viewer` a chance to be wrong by
/// keeping `scan` running long enough to record a kill that arrives late.
/// 12 s is shorter than one 16.362 s sweep interval, so whether a further sweep
/// falls inside the tail is left to the phase of the region's frame counter and
/// is not claimed; what the tail always witnesses is that no further kill
/// arrives while it is watched.
const AFTER_KILL: Duration = Duration::from_secs(12);

/// One rezzed box, as both circuits see it.
struct Rez {
    /// `a` or `b`, the order the scenario rezzed them in. The object's uuid is
    /// never written down: it is new on every run and would not survive into a
    /// fixture.
    key: &'static str,
    full_id: Uuid,
    /// The local id each circuit was told for the box. The pin allocates local
    /// ids from one scene-wide counter (`SceneBase.AllocateLocalId`,
    /// `SceneBase.cs` 286-293 at Pin10 `7dbaf74dd6`), so a run shows the same
    /// number in both fields. They are kept apart because a kill is matched
    /// against the id the circuit that received it was told, and the recording
    /// states what each circuit was told rather than assuming they agree.
    owner_local: u32,
    chat_local: u32,
    /// The `UpdateFlags` word the arrival update carried, and the word the last
    /// edit left.
    word: u32,
    /// The word after the temporary bit went on.
    after_set: Option<u32>,
    /// The word after it came off again.
    after_clear: Option<u32>,
    /// The word an outstanding edit's echo must differ from, and whether that
    /// edit fills the clear slot rather than the set slot. Differing is not
    /// enough to answer the edit: the word must also carry the bit state the
    /// edit asked for, and one that does not is recorded as the candidate the
    /// timeout names while the edit stays outstanding (`note_word`).
    pending: Option<u32>,
    clearing: bool,
    /// The `Instant` this object's temporary bit was turned on. A later clear
    /// does not move it: the pin stamps expiry only on the 0→1 transition
    /// (`AddFlag`, `SceneObjectPart.cs` 2158-2170 at Pin10), and `kill_ms`
    /// measures from here.
    set_at: Option<Instant>,
    /// Whether the owner asked for this object's family after its kill.
    asked: bool,
    /// Whether that request was answered.
    answered: Option<bool>,
    owner_kill_ms: Option<u64>,
    chat_kill_ms: Option<u64>,
    owner_kills: u32,
    chat_kills: u32,
}

pub async fn run(http: &reqwest::Client, harness: &Harness) -> Result<String, String> {
    let (mut owner, _) = super::enter(http, harness, &harness.owner, "last").await?;
    let (mut chat, _) = match super::enter(http, harness, &harness.chat, "last").await {
        Ok(pair) => pair,
        Err(error) => {
            let _ = leave(harness, &mut owner, &harness.owner).await;
            return Err(error);
        }
    };
    let result = capture(harness, &mut owner, &mut chat).await;
    let owner_logout =
        super::leave_while_driving(harness, &mut owner, &harness.owner, &mut chat).await;
    let chat_logout = leave(harness, &mut chat, &harness.chat).await;
    result.and(owner_logout).and(chat_logout)?;
    // The line names what `capture` enforces and nothing more: the two flag
    // edits' echoed words and the first box's kill inside the 86 s sweep wait.
    // The second viewer's kill and the second box's answer are recorded in the
    // file written above and judged by `xtask/src/temp_objects.rs`, so claiming
    // them here would be the overclaim the comparator's own pass line was
    // corrected for — a run whose second circuit took no kill, or whose second
    // box never answered, still reaches this line.
    Ok(
        "temp-objects: two boxes marked temporary, the second's flag taken off and the first killed on the owner's circuit within the sweep wait\nlive: run passed"
            .into(),
    )
}

/// The three flag edits the capture walk makes, as `(index, temporary)`: the
/// second box's bit goes on first, then the first box's, then the second box's
/// comes off. The guard test in `tests` checks the relationships this order
/// rests on.
///
/// The order is the falsification window's guarantee. The pin stamps the
/// deadline only when the bit goes on (`AddFlag`, 0→1 only, `SceneObjectPart.cs`
/// 2158-2170 at Pin10) and `RemFlag` writes nothing to it (3207-3210), so a
/// server that deletes at the deadline while ignoring the flag — the behaviour
/// this row exists to catch — deletes the second box at the first sweep after
/// *its* deadline. With the second box's bit going on first, that deadline
/// falls strictly before the first box's, so the sweep that kills the first
/// box has already passed the second one's: the wrong deletion lands at that
/// sweep or an earlier one, while `scan` is still watching, and
/// `second_survived_on_every_viewer` refuses the run. Marking the first box
/// first separates the two deadlines in the other order: the sweep that kills
/// the first box can fall between them, the wrong deletion then waits for the
/// next sweep 16.362 s later (`Scene.cs` 391, 1857 at the shipped frame time),
/// and the 12 s tail (`AFTER_KILL`) ends before it — the recorded fixture
/// would be byte-identical and the run would pass with the wrong server.
const EDITS: [(usize, bool); 3] = [(1, true), (0, true), (1, false)];

async fn capture(harness: &Harness, owner: &mut Session, chat: &mut Session) -> Result<(), String> {
    let mut known = super::edit_transform::collect_known(owner, chat).await?;
    let mut rezzed = Vec::new();
    for (key, at, landed) in [
        ("a", FIRST_AT, FIRST_LANDED),
        ("b", SECOND_AT, SECOND_LANDED),
    ] {
        owner
            .send(
                &world::box_at(owner.agent(), at, Vec3::from_array(BOX_SCALE)),
                true,
            )
            .await
            .map_err(|error| error.to_string())?;
        let (seen, word, other) = wait_box(owner, chat, &known, landed).await?;
        known.insert(seen.full_id);
        rezzed.push(Rez {
            key,
            full_id: seen.full_id,
            owner_local: seen.local_id,
            chat_local: other.local_id,
            word,
            after_set: None,
            after_clear: None,
            pending: None,
            clearing: false,
            set_at: None,
            asked: false,
            answered: None,
            owner_kill_ms: None,
            chat_kill_ms: None,
            owner_kills: 0,
            chat_kills: 0,
        });
    }
    if rezzed.len() != 2 {
        return Err(format!("expected two boxes, rezzed {}", rezzed.len()));
    }

    // Both flags go on before either comes off, and the second box's goes on
    // first, so its deadline falls before the first box's and a wrong deletion
    // of it is witnessed while the first box is still being waited for or at
    // the sweep that kills it. `EDITS` carries the order; the guard test names
    // what it guarantees.
    for &(index, temporary) in &EDITS {
        edit_flag(owner, chat, &mut rezzed, index, temporary).await?;
    }

    let deadline = Instant::now() + SWEEP_WAIT;
    while Instant::now() < deadline && rezzed[0].owner_kill_ms.is_none() {
        drive(owner, chat).await?;
        scan(owner, chat, &mut rezzed)?;
    }
    if rezzed[0].owner_kill_ms.is_none() {
        return Err(format!(
            "no KillObject for box {} on the owner's circuit within {SWEEP_WAIT:?}, after {} kill packet(s)",
            rezzed[0].key, rezzed[0].owner_kills
        ));
    }

    // The second box answers an object request after the first one's kill, and
    // then stays watched long enough that a late kill of it would be recorded
    // rather than missed.
    let request = world::request_properties(owner.agent(), rezzed[1].full_id);
    owner
        .send(&request, true)
        .await
        .map_err(|error| error.to_string())?;
    rezzed[1].asked = true;
    let deadline = Instant::now() + WAIT;
    while Instant::now() < deadline && rezzed[1].answered.is_none() {
        drive(owner, chat).await?;
        scan(owner, chat, &mut rezzed)?;
    }
    rezzed[1].answered.get_or_insert(false);
    let deadline = Instant::now() + AFTER_KILL;
    while Instant::now() < deadline {
        drive(owner, chat).await?;
        scan(owner, chat, &mut rezzed)?;
    }

    let path = harness.region_log.with_extension("temp-objects.txt");
    let side = if harness.home_ferroan {
        "ferroan"
    } else {
        "csharp"
    };
    std::fs::write(&path, recording_text(side, &rezzed))
        .map_err(|error| format!("could not write {}: {error}", path.display()))
}

/// The `UpdateFlags` word an edit starts from: the word the last edit left, or
/// the arrival word when none has.
fn echo_from(rez: &Rez) -> u32 {
    rez.after_set.unwrap_or(rez.word)
}

/// One flag edit and the full update that echoes it. `SceneObjectPart` ends
/// `UpdatePrimFlags` with `HasGroupChanged = true; ScheduleFullUpdate();`
/// (5022-5026 at Pin10), so the edited word comes back in a whole `ObjectUpdate`
/// and nowhere else; a packet with no block for this object is not an answer
/// about it.
async fn edit_flag(
    owner: &mut Session,
    chat: &mut Session,
    rezzed: &mut [Rez],
    index: usize,
    temporary: bool,
) -> Result<(), String> {
    let from = echo_from(&rezzed[index]);
    let packet = world::flag_update(owner.agent(), from, rezzed[index].owner_local, temporary);
    rezzed[index].pending = Some(from);
    rezzed[index].clearing = !temporary;
    owner
        .send(&packet, true)
        .await
        .map_err(|error| error.to_string())?;
    // The anchor of the measured lifetime is stamped only when the bit goes
    // on: the pin stamps expiry in `AddFlag` on the 0→1 transition only and
    // `RemFlag` writes nothing to it, so a clear leaves `set_at` where the
    // set put it. Stamping on both edits would overwrite the start of the
    // interval this recording measures, while the capture witness beside it
    // (`flag_at`, read from the flag packet itself) measures from the set
    // alone — the two witnesses would stop measuring the same interval.
    if temporary {
        rezzed[index].set_at = Some(Instant::now());
    }
    let deadline = Instant::now() + WAIT;
    while Instant::now() < deadline && rezzed[index].pending.is_some() {
        drive(owner, chat).await?;
        scan(owner, chat, rezzed)?;
    }
    // The edit is answered only by a word carrying the bit it asked for
    // (`note_word`), so a word still outstanding here means no such word
    // arrived within the wait. A differing word was recorded meanwhile if the
    // region answered with the wrong bit, and the message names it: an update
    // that moved without the asked bit and no update at all are different
    // faults, and the first one is the witness that the region did hear the
    // edit and did not answer it.
    if rezzed[index].pending.is_some() {
        let echoed = if temporary {
            rezzed[index].after_set
        } else {
            rezzed[index].after_clear
        };
        return Err(match echoed {
            Some(word) => format!(
                "box {} echoed {word:?}, whose temporary bit is {}, and no word carrying the bit the edit asked for arrived within {WAIT:?}",
                rezzed[index].key,
                if word & world::FLAG_TEMPORARY != 0 {
                    "on"
                } else {
                    "off"
                }
            ),
            None => format!(
                "box {} did not echo its {} flag edit within {WAIT:?}",
                rezzed[index].key,
                if temporary {
                    "temporary"
                } else {
                    "cleared temporary"
                }
            ),
        });
    }
    Ok(())
}

/// Drains both circuits into `rezzed`. The owner's carry the flag echoes and
/// the properties answer; both carry the kills. An alert is a refusal of the
/// edit, so it stops the run rather than being recorded.
fn scan(owner: &mut Session, chat: &mut Session, rezzed: &mut [Rez]) -> Result<(), String> {
    // The kills are timestamped with the `Instant` each packet arrived, carried
    // with it through the inbox, and not with one sampled here: pumping the
    // other circuit between arrival and scan moved a loopback run's recorded
    // time across the window's boundary, and the recording is a witness to the
    // wire, not to the scheduler.
    while let Some((arrived, packet)) = owner.poll_inbox_at() {
        if let Some(text) = world::alert_text(&packet) {
            return Err(format!("the region refused an edit with \"{text}\""));
        }
        for rez in rezzed.iter_mut() {
            if let Some(word) = world::prim_flags(&packet, rez.owner_local) {
                note_word(rez, word);
            }
            if world::killed(&packet).contains(&rez.owner_local) {
                note_kill(rez, true, arrived);
            }
            // `asked` is the whole gate. The request is sent only once the
            // first box's kill has been seen, so a row that was asked is by
            // construction a row asked after that kill; testing *this* object's
            // kill here would test the wrong box, and the second box is the one
            // that is never killed.
            if rez.asked
                && rez.answered.is_none()
                && world::property_name(&packet, rez.full_id).is_some()
            {
                rez.answered = Some(true);
            }
        }
    }
    while let Some((arrived, packet)) = chat.poll_inbox_at() {
        if let Some(text) = world::alert_text(&packet) {
            return Err(format!("the region refused an edit with \"{text}\""));
        }
        for rez in rezzed.iter_mut() {
            if world::killed(&packet).contains(&rez.chat_local) {
                note_kill(rez, false, arrived);
            }
        }
    }
    Ok(())
}

/// Records a full update's word against an outstanding edit. A word that
/// differs from the word the edit started from is a candidate for the echo and
/// is recorded as one, but it answers the edit only when it carries the bit
/// state that edit asked for: the pin's `AddFlag` puts the bit on and
/// `UpdatePrimFlags` ends with `ScheduleFullUpdate` (`SceneObjectPart.cs`
/// 5022-5026 at Pin10), so the echo of a set carries the bit on and the echo
/// of a clear carries it off, and a differing word without that bit is not an
/// answer about the temporary flag. It stays a candidate — recorded in the
/// slot the edit fills, where the timeout's message names it — and the edit
/// stays outstanding.
///
/// The distinction is a witnessed race, not a hypothetical one. The rez
/// sequence's own updates can still be in flight when an edit goes out: the
/// region's post-landing full updates are words that differ from the word the
/// edit started from without carrying the bit. With the second box marked
/// first, its edit went out immediately after its arrival wait, and both
/// servers' runs consumed the settled word (268568892, the bit off) as the
/// set's echo and failed on it; the schedule that marked the first box first
/// had absorbed those updates during the first box's echo wait, which is why
/// the race was unreachable before the reorder.
fn note_word(rez: &mut Rez, word: u32) {
    let Some(from) = rez.pending else { return };
    if word == from {
        return;
    }
    if rez.clearing {
        rez.after_clear = Some(word);
    } else {
        rez.after_set = Some(word);
    }
    if (word & world::FLAG_TEMPORARY != 0) == !rez.clearing {
        rez.pending = None;
    }
}

/// Counts a kill and takes the first one's elapsed time from this object's own
/// flag packet to the packet's arrival on its circuit. `arrived` is the
/// `Instant` the session took when the datagram came off the wire; sampling
/// the clock here instead would measure the time between arrival and this
/// scan, which is however long the reader took to pump other circuits first.
fn note_kill(rez: &mut Rez, owner: bool, arrived: Instant) {
    let (counted, elapsed) = if owner {
        (&mut rez.owner_kills, &mut rez.owner_kill_ms)
    } else {
        (&mut rez.chat_kills, &mut rez.chat_kill_ms)
    };
    *counted += 1;
    if elapsed.is_none()
        && let Some(sent) = rez.set_at
    {
        *elapsed = Some(arrived.saturating_duration_since(sent).as_millis() as u64);
    }
}

/// Waits until both circuits show the box the owner just rezzed, and returns
/// the owner's view with the `UpdateFlags` word its arrival update carried.
async fn wait_box(
    owner: &mut Session,
    chat: &mut Session,
    known: &BTreeSet<Uuid>,
    landed: [f32; 3],
) -> Result<(SeenObject, u32, SeenObject), String> {
    let deadline = Instant::now() + WAIT;
    let mut owner_seen: Option<(SeenObject, u32)> = None;
    let mut chat_seen: Option<SeenObject> = None;
    while Instant::now() < deadline {
        drive(owner, chat).await?;
        while let Some(packet) = owner.poll_inbox() {
            for object in world::objects_in(&packet) {
                if !arrived(&object, known, landed) {
                    continue;
                }
                if let Some(flags) = world::prim_flags(&packet, object.local_id) {
                    owner_seen = Some((object, flags));
                }
            }
        }
        while let Some(packet) = chat.poll_inbox() {
            for object in world::objects_in(&packet) {
                if arrived(&object, known, landed) {
                    chat_seen = Some(object);
                }
            }
        }
        if let (Some((seen, flags)), Some(other)) = (&owner_seen, &chat_seen)
            && seen.full_id == other.full_id
        {
            return Ok((*seen, *flags, *other));
        }
    }
    Err(format!(
        "the box at {landed:?} was not on both circuits within {WAIT:?}, owner {owner_seen:?}, second viewer {chat_seen:?}"
    ))
}

fn arrived(object: &SeenObject, known: &BTreeSet<Uuid>, landed: [f32; 3]) -> bool {
    object.pcode == world::PCODE_PRIM
        && !known.contains(&object.full_id)
        && near(object.position, landed, 0.05)
        && near(object.scale, BOX_SCALE, 0.02)
}

async fn drive(owner: &mut Session, chat: &mut Session) -> Result<(), String> {
    owner.drive(STEP).await.map_err(|error| error.to_string())?;
    chat.drive(STEP).await.map_err(|error| error.to_string())
}

fn near(left: [f32; 3], right: [f32; 3], epsilon: f32) -> bool {
    left.iter()
        .zip(right)
        .all(|(a, b)| (a - b).abs() <= epsilon)
}

/// The run's evidence, beside the region's own log. No uuid, no address and no
/// session id is in it: an object is named by the key the scenario gave it, and
/// the only numbers are local ids, flag words and elapsed milliseconds. The
/// published fixture carries none of those either.
fn recording_text(side: &str, rezzed: &[Rez]) -> String {
    let mut text = format!(
        "# Q892 temporary objects\n\
         # side: {side}\n\
         # columns: viewer object local_id after_set after_clear kill_ms kills answered\n\
         # viewer: owner is the estate editor, chat is the second viewer in the region\n\
         # after_set after_clear: the UpdateFlags word the owner circuit echoed for this object; the second viewer edits nothing, so its rows carry - in both\n\
         # kill_ms: milliseconds from this object's temporary bit going on to the arrival of the first KillObject on that circuit\n\
         # answered: whether the owner's properties request for the object was answered after the first object's kill\n",
    );
    for (viewer, owner) in [("owner", true), ("chat", false)] {
        for rez in rezzed {
            // Each row names the local id its own circuit was told. The pin
            // hands out local ids from one scene-wide counter
            // (`SceneBase.AllocateLocalId`, `SceneBase.cs` 286-293 at Pin10
            // `7dbaf74dd6`), so a run shows the same number on both rows;
            // writing both is what makes that a recorded fact rather than an
            // assumption, and the comparator matches a kill datagram to an
            // object by the id the circuit that received it was told.
            let local = if owner {
                rez.owner_local
            } else {
                rez.chat_local
            };
            let kill_ms = if owner {
                rez.owner_kill_ms
            } else {
                rez.chat_kill_ms
            };
            let kills = if owner {
                rez.owner_kills
            } else {
                rez.chat_kills
            };
            // Only the owner edits, so only the owner's circuit echoes an edit.
            // The second viewer's rows would otherwise carry the owner's words
            // copied into them, and the file would state a fact the chat
            // circuit never sent.
            let (after_set, after_clear) = if owner {
                (number(rez.after_set), number(rez.after_clear))
            } else {
                ("-".to_string(), "-".to_string())
            };
            let answered = if owner && rez.asked {
                match rez.answered {
                    Some(true) => "yes",
                    Some(false) => "no",
                    None => "-",
                }
            } else {
                "-"
            };
            text.push_str(&format!(
                "{viewer} {} {} {} {} {} {} {answered}\n",
                rez.key,
                local,
                after_set,
                after_clear,
                number(kill_ms),
                kills,
            ));
        }
    }
    text
}

fn number(value: Option<impl std::fmt::Display>) -> String {
    value.map_or_else(|| "-".to_string(), |value| value.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::Agent;
    use ferroan_protocol::msgs::{
        KillObject, ObjectFlagUpdate, ObjectUpdate, PacketAck, kill_object, object_update,
        packet_ack,
    };
    use ferroan_protocol::{Msg, build_packet, parse_packet};
    use std::collections::HashSet;
    use std::net::SocketAddr;
    use tokio::net::UdpSocket;
    use tokio::sync::mpsc;

    /// The edit schedule's own relationships, checked where the schedule lives.
    /// Each box's bit goes on exactly once — a second set after a clear would
    /// stamp a second deadline — the only clear is the second box's and it is
    /// the last edit, so both flags are on before either comes off, and the
    /// second box's set precedes the first box's. That last relationship is
    /// the one the falsification window rests on: it puts the second box's
    /// deadline strictly before the first box's, so the sweep that kills the
    /// first box has already passed the second one's and a server deleting at
    /// deadlines while ignoring the flag kills the second box inside the
    /// watched window instead of at a sweep the 12 s tail outlasts.
    #[test]
    fn the_edit_schedule_puts_the_cleared_boxes_deadline_before_the_killed_ones() {
        for box_index in [0usize, 1] {
            let sets = EDITS
                .iter()
                .filter(|&&(i, temporary)| i == box_index && temporary)
                .count();
            assert_eq!(sets, 1, "box {box_index}'s bit goes on exactly once");
        }
        let clears: Vec<usize> = EDITS
            .iter()
            .filter(|&&(_, temporary)| !temporary)
            .map(|&(i, _)| i)
            .collect();
        assert_eq!(clears, vec![1], "the second box is the only one cleared");
        let cleared = EDITS
            .iter()
            .position(|&(_, temporary)| !temporary)
            .expect("the schedule clears exactly once");
        assert_eq!(
            cleared,
            EDITS.len() - 1,
            "the clear is the last edit, so both flags go on before either comes off"
        );
        let second_set = EDITS
            .iter()
            .position(|&(i, temporary)| i == 1 && temporary)
            .expect("the second box is set");
        let first_set = EDITS
            .iter()
            .position(|&(i, temporary)| i == 0 && temporary)
            .expect("the first box is set");
        assert!(
            second_set < first_set,
            "the second box's bit must go on before the first box's, or the sweep that kills the first can fall before the second's deadline and its wrong deletion lands outside the watched tail"
        );
    }

    /// A word that differs from the one an edit started from is the edit's
    /// echo only when it carries the bit state the edit asked for. The asked
    /// states are the pin's: `AddFlag` puts the bit on and `UpdatePrimFlags`
    /// ends with `ScheduleFullUpdate` (`SceneObjectPart.cs` 5022-5026 at
    /// Pin10), so a set's echo carries the bit on and a clear's carries it
    /// off — the two words a recorded run holds, 805439804 after the set and
    /// 268568892 after the clear with `FLAG_TEMPORARY` = 0x20000000 between
    /// them. Those two are the witness and not this test's inputs. Out of the
    /// pair the guard's case needs a set started from its bit-on member or a
    /// clear from its bit-off one — a box already carrying the state the edit
    /// asks for, which is not the state either edit here starts from — while
    /// from the starts the row's boxes have, the member that differs is the
    /// other and it carries the asked bit: it is the echo. Both slots are
    /// therefore driven from `PROBE_WORD` below, and the guard's word in each
    /// carries `0x100`, a bit that is not this one. The race is witnessed:
    /// both servers' runs, with the second box marked first, consumed the
    /// settled word (268568892, bit off) as the set's echo and failed on it.
    /// Against the matcher this replaced — the first differing word cleared
    /// the edit — the test fails at its second assertion, the wrong-bit word
    /// having consumed the edit before the echo arrived.
    #[test]
    fn a_word_without_the_asked_bit_does_not_consume_the_outstanding_edit() {
        let mut rez = probe_rez();
        rez.pending = Some(PROBE_WORD);
        rez.clearing = false;
        note_word(&mut rez, PROBE_WORD | 0x100);
        assert_eq!(
            rez.after_set,
            Some(PROBE_WORD | 0x100),
            "the differing word is recorded as the candidate the timeout names"
        );
        assert_eq!(
            rez.pending,
            Some(PROBE_WORD),
            "the edit stays outstanding: a word without the asked bit is not its echo"
        );
        note_word(&mut rez, PROBE_WORD | world::FLAG_TEMPORARY);
        assert_eq!(
            rez.after_set,
            Some(PROBE_WORD | world::FLAG_TEMPORARY),
            "the echo replaces the candidate in the set slot"
        );
        assert_eq!(
            rez.pending, None,
            "the word carrying the asked bit answered the edit"
        );

        // The clear slot is the mirror: the ask is the bit off, and a word
        // that moved while still carrying the bit is a candidate there too.
        let mut clearing = probe_rez();
        let on = PROBE_WORD | world::FLAG_TEMPORARY;
        clearing.pending = Some(on);
        clearing.clearing = true;
        note_word(&mut clearing, on | 0x100);
        assert_eq!(
            clearing.pending,
            Some(on),
            "a word that moved while still carrying the bit is not a clear's echo"
        );
        note_word(&mut clearing, PROBE_WORD);
        assert_eq!(
            clearing.pending, None,
            "the bit-off word answered the clear"
        );
        assert_eq!(clearing.after_clear, Some(PROBE_WORD));
    }

    /// The recording names an object by its key and never by its uuid, so the
    /// same run read twice gives the same text and the two legs can be
    /// compared. A uuid, a session id or an address in this file would break
    /// that, and this is the test that says so.
    #[test]
    fn the_recording_carries_no_identity() {
        let first = Uuid::from_u128(1);
        let second = Uuid::from_u128(2);
        let rezzed = vec![
            fixture_rez("a", first, 11, 21),
            fixture_rez("b", second, 12, 22),
        ];
        let text = recording_text("csharp", &rezzed);
        assert!(
            !text.contains(&first.to_string()),
            "named the first uuid: {text}"
        );
        assert!(
            !text.contains(&second.to_string()),
            "named the second uuid: {text}"
        );
        let rows: Vec<&str> = text.lines().filter(|line| !line.starts_with('#')).collect();
        assert_eq!(rows.len(), 4, "two viewers over two objects: {text}");
        for row in rows {
            assert_eq!(row.split(' ').count(), 8, "eight columns: {row}");
        }
    }

    /// Each row names the local id of the circuit it belongs to. The pin's
    /// allocator is scene-wide (`SceneBase.AllocateLocalId`,
    /// `SceneBase.cs` 286-293), so a real run shows the same number in both
    /// rows and this fixture's two different numbers do not occur. They are
    /// different here on purpose: the wiring this test guards against — one
    /// circuit's field written into both rows — is invisible when the two
    /// happen to hold the same value, and that is the bug this caught in the
    /// first run.
    ///
    /// Finding each row by its viewer column and then reading its id is what
    /// witnesses the second half of the claim, that the two rows are told apart
    /// by that column rather than by their position: if the writer put one
    /// circuit's row where the other belongs, or wrote the column from a
    /// variable rather than from the loop, one of the two finds would return
    /// the wrong line and the id beside it would not match. The viewer column
    /// itself is not re-asserted here, because a line found by `starts_with`
    /// already begins with what it was found by and an assertion to that
    /// effect could not fail.
    #[test]
    fn each_row_carries_the_local_id_of_its_own_circuit() {
        let rezzed = vec![fixture_rez("a", Uuid::from_u128(1), 11, 21)];
        let text = recording_text("csharp", &rezzed);
        let owner_row = text
            .lines()
            .find(|line| line.starts_with("owner "))
            .expect("an owner row");
        let chat_row = text
            .lines()
            .find(|line| line.starts_with("chat "))
            .expect("a chat row");
        assert_eq!(owner_row.split(' ').nth(2), Some("11"));
        assert_eq!(chat_row.split(' ').nth(2), Some("21"));
    }

    /// The second viewer makes no edit, so its rows carry no flag word and no
    /// answer. Writing the owner's readings into them instead would put a fact
    /// in the file that the chat circuit never sent, and the comparator reads
    /// the owner's rows for the flags and the answer, so nothing downstream
    /// would have noticed.
    #[test]
    fn the_second_viewers_rows_carry_no_word_of_its_own() {
        let mut rez = fixture_rez("a", Uuid::from_u128(1), 11, 21);
        rez.after_set = Some(2);
        rez.after_clear = Some(3);
        rez.owner_kill_ms = Some(4);
        rez.owner_kills = 5;
        rez.chat_kill_ms = Some(6);
        rez.chat_kills = 7;
        rez.asked = true;
        rez.answered = Some(true);
        let text = recording_text("csharp", &[rez]);
        let chat_row = text
            .lines()
            .find(|line| line.starts_with("chat "))
            .expect("a chat row");
        let fields: Vec<&str> = chat_row.split(' ').collect();
        // Columns 3 and 4 are the two flag words and column 7 the answer; the
        // header order is pinned by `every_column_sits_under_its_own_name`.
        assert_eq!(&fields[3..5], &["-", "-"], "no echo of its own: {chat_row}");
        assert_eq!(fields[7], "-", "asked nothing: {chat_row}");
        // Its own kills are still its own: the second viewer is the witness to
        // the first object's delete, and that is what the scenario is for.
        assert_eq!(fields[5], "6", "the chat circuit's own elapsed: {chat_row}");
        assert_eq!(fields[6], "7", "the chat circuit's own count: {chat_row}");
    }

    /// Every column under the name the header gives it. The header and the rows
    /// are two literals in one function, so nothing but a test keeps them
    /// together, and the fixture below gives every column a different figure so
    /// a column that drifts out of place contradicts its own name.
    #[test]
    fn every_column_sits_under_its_own_name() {
        let mut rez = fixture_rez("a", Uuid::from_u128(1), 11, 21);
        rez.after_set = Some(2);
        rez.after_clear = Some(3);
        rez.owner_kill_ms = Some(4);
        rez.owner_kills = 5;
        rez.asked = true;
        rez.answered = Some(true);
        let text = recording_text("csharp", &[rez]);
        let header = text
            .lines()
            .find(|line| line.starts_with("# columns:"))
            .expect("a column header")
            .trim_start_matches("# columns:")
            .trim();
        let row: Vec<&str> = text
            .lines()
            .find(|line| line.starts_with("owner "))
            .expect("an owner row")
            .split(' ')
            .collect();
        let names: Vec<&str> = header.split(' ').collect();
        assert_eq!(
            names.len(),
            row.len(),
            "the header names {} columns and the row holds {}: {text}",
            names.len(),
            row.len()
        );
        for (name, value) in names.iter().zip(&row) {
            match *name {
                "viewer" => assert_eq!(*value, "owner"),
                "object" => assert_eq!(*value, "a"),
                "local_id" => assert_eq!(*value, "11"),
                "after_set" => assert_eq!(*value, "2"),
                "after_clear" => assert_eq!(*value, "3"),
                "kill_ms" => assert_eq!(*value, "4"),
                "kills" => assert_eq!(*value, "5"),
                "answered" => assert_eq!(*value, "yes"),
                other => panic!("the header names a column {other:?} no check reads"),
            }
        }
    }

    /// A missing figure is a dash, never a zero: `kill_ms` of `-` and `kill_ms`
    /// of `0` say different things about a kill that did and did not arrive, and
    /// the comparator turns the first into `unjudged` and the second into a
    /// reading inside the window.
    #[test]
    fn an_absent_figure_is_a_dash_and_not_a_zero() {
        let mut rez = fixture_rez("a", Uuid::from_u128(1), 11, 21);
        rez.owner_kill_ms = None;
        let arrival = rez.word;
        rez.after_clear = Some(arrival);
        let text = recording_text("csharp", &[rez]);
        let row = text
            .lines()
            .find(|line| line.starts_with("owner "))
            .expect("an owner row");
        let fields: Vec<&str> = row.split(' ').collect();
        // Column 4 is `after_clear` and column 5 is `kill_ms`, which
        // `every_column_sits_under_its_own_name` pins against the header.
        assert_eq!(
            fields[4],
            arrival.to_string(),
            "the cleared word is the word back"
        );
        assert_eq!(fields[5], "-", "no kill was recorded");
        assert_eq!(
            fields[2], "11",
            "the owner's row names the owner's own local id"
        );
    }

    /// The local id and the base `UpdateFlags` word the probes' region works
    /// with. 8 carries no temporary bit, so each edit's echo differs from the
    /// word the edit started from and `note_word` fires.
    const PROBE_LOCAL: u32 = 77_001;
    const PROBE_WORD: u32 = 8;
    /// The gap between the two edits in the second probe, and the figure the
    /// recorded `kill_ms` must reach when its anchor is the set. The gap is
    /// twenty times the wait loop's own latency on a loaded machine, so the
    /// two candidate anchors cannot be confused by scheduling noise.
    const PROBE_GAP_MS: u64 = 1000;
    /// The bound on a whole probe. Every wait inside is smaller; this is the
    /// failure detector that keeps a stuck probe from hanging the suite.
    const PROBE_DEADLINE: Duration = Duration::from_secs(45);

    /// The fake region both timing probes are driven by: one loopback circuit
    /// that acks what the session sends reliably, echoes an `ObjectFlagUpdate`
    /// the way `SceneObjectPart` ends `UpdatePrimFlags` (`SceneObjectPart.cs`
    /// 5022-5026 at Pin10), and sends one `KillObject` per command the test
    /// gives it.
    ///
    /// It is silent in every other way. A resent packet — the same sequence
    /// again — is dropped without a reply, and nothing else ever goes on the
    /// wire, so a `Session::received()` count taken after the last echo counts
    /// kills alone and the probe's wait loop cannot end on a stray datagram.
    /// The task ends when the command channel closes, when its 60 s deadline
    /// passes, or when the probe's `Drop` aborts it: nothing outlives the test.
    struct ProbeRegion {
        kill: mpsc::UnboundedSender<u32>,
        handle: tokio::task::JoinHandle<()>,
    }

    impl Drop for ProbeRegion {
        fn drop(&mut self) {
            self.handle.abort();
        }
    }

    fn spawn_probe_region(sock: UdpSocket) -> ProbeRegion {
        let (kill, mut commands) = mpsc::unbounded_channel::<u32>();
        let handle = tokio::spawn(async move {
            let mut buf = [0u8; ferroan_protocol::packet::MAX_DATAGRAM];
            let mut seq = 1u32;
            let mut seen = HashSet::new();
            let mut peer: Option<SocketAddr> = None;
            let deadline = Instant::now() + Duration::from_secs(60);
            while Instant::now() < deadline {
                let received =
                    tokio::time::timeout(Duration::from_millis(20), sock.recv_from(&mut buf)).await;
                if let Ok(Ok((len, from))) = &received {
                    // Whoever sent last is who the kill goes to: the session's
                    // `UseCircuitCode` is the first packet, and every packet
                    // after it on this socket comes from the same circuit.
                    peer = Some(*from);
                    if let Ok(packet) = parse_packet(&buf[..*len])
                        && !seen.contains(&packet.sequence)
                    {
                        seen.insert(packet.sequence);
                        if packet.reliable() {
                            let mut ack = PacketAck::default();
                            ack.packets.push(packet_ack::Packets {
                                id: packet.sequence,
                            });
                            send_probe(&sock, *from, &mut seq, &ack, false).await;
                        }
                        if packet.id == ObjectFlagUpdate::ID
                            && let Ok(flag) = packet.decode::<ObjectFlagUpdate>()
                        {
                            let mut update = ObjectUpdate::default();
                            update.object_data.push(object_update::ObjectData {
                                id: flag.agent_data.object_local_id,
                                full_id: Uuid::from_u128(7),
                                p_code: world::PCODE_PRIM,
                                update_flags: if flag.agent_data.is_temporary {
                                    PROBE_WORD | world::FLAG_TEMPORARY
                                } else {
                                    PROBE_WORD & !world::FLAG_TEMPORARY
                                },
                                ..object_update::ObjectData::default()
                            });
                            send_probe(&sock, *from, &mut seq, &update, false).await;
                        }
                    }
                }
                match commands.try_recv() {
                    Ok(local) => {
                        if let Some(peer) = peer {
                            let mut message = KillObject::default();
                            message
                                .object_data
                                .push(kill_object::ObjectData { id: local });
                            send_probe(&sock, peer, &mut seq, &message, true).await;
                        }
                    }
                    Err(mpsc::error::TryRecvError::Disconnected) => break,
                    Err(_) => {}
                }
            }
        });
        ProbeRegion { kill, handle }
    }

    async fn send_probe<M: Msg>(
        sock: &UdpSocket,
        to: SocketAddr,
        seq: &mut u32,
        msg: &M,
        reliable: bool,
    ) {
        let mut bytes = Vec::new();
        build_packet(msg, *seq, reliable, false, &[], &mut bytes).unwrap();
        *seq = seq.wrapping_add(1);
        let _ = sock.send_to(&bytes, to).await;
    }

    /// The scaffolding both probes stand on: the fake region on one loopback
    /// socket, a second session whose "region" is a socket nobody reads — the
    /// chat circuit carries nothing in either probe and must not answer — and
    /// the dummy socket kept alive for the probes' whole life.
    async fn probe_scaffolding() -> (Session, Session, ProbeRegion, UdpSocket) {
        let region_sock = UdpSocket::bind("127.0.0.1:0")
            .await
            .expect("the region socket binds");
        let dummy = UdpSocket::bind("127.0.0.1:0")
            .await
            .expect("the dummy socket binds");
        let region_addr = region_sock.local_addr().expect("the region address");
        let dummy_addr = dummy.local_addr().expect("the dummy address");
        let region = spawn_probe_region(region_sock);
        let owner = Session::connect(region_addr, probe_agent())
            .await
            .expect("the owner connects");
        let chat = Session::connect(dummy_addr, probe_agent())
            .await
            .expect("the chat connects");
        (owner, chat, region, dummy)
    }

    fn probe_agent() -> Agent {
        Agent {
            agent_id: Uuid::from_u128(1),
            session_id: Uuid::from_u128(2),
            circuit_code: 42,
        }
    }

    fn probe_rez() -> Rez {
        let mut rez = fixture_rez("a", Uuid::from_u128(7), PROBE_LOCAL, PROBE_LOCAL + 1);
        rez.word = PROBE_WORD;
        rez.after_set = None;
        rez.after_clear = None;
        rez.owner_kill_ms = None;
        rez.chat_kill_ms = None;
        rez.owner_kills = 0;
        rez.chat_kills = 0;
        rez.asked = false;
        rez.answered = None;
        rez.set_at = None;
        rez
    }

    /// The kill is timestamped when the packet arrived, not when the inbox was
    /// drained. The kill is driven to the owner's circuit and waited for there;
    /// then the chat circuit — which carries nothing at all — is pumped for
    /// 800 ms before `scan` runs. Arrival happened before the pump began, so
    /// the recorded figure cannot exceed the pump's own bound, and the pump is
    /// the whole separation: no scheduler margin enters either side of the
    /// comparison. The scan that samples the clock runs after the pump, so a
    /// recording timestamped at the scan fails by roughly the pump's length.
    #[tokio::test]
    async fn the_kill_is_timestamped_when_it_arrived_not_when_the_inbox_was_drained() {
        tokio::time::timeout(PROBE_DEADLINE, probe_a())
            .await
            .expect("the first probe finished inside its deadline")
    }

    async fn probe_a() {
        let (mut owner, mut chat, region, _dummy) = probe_scaffolding().await;
        // The connect ack is processed while the region is still quiet, so the
        // count taken below counts the kill alone.
        owner
            .drive(Duration::from_millis(300))
            .await
            .expect("the settle drive");
        let mut rezzed = vec![probe_rez()];
        let t_set = Instant::now();
        rezzed[0].set_at = Some(t_set);
        let before = owner.received();
        region
            .kill
            .send(rezzed[0].owner_local)
            .expect("the command reaches the region");
        let deadline = Instant::now() + Duration::from_secs(5);
        while owner.received() == before && Instant::now() < deadline {
            owner
                .drive(Duration::from_millis(20))
                .await
                .expect("the owner drives");
        }
        assert!(
            owner.received() > before,
            "the region's kill never arrived on the owner's circuit"
        );
        // The pump that used to move the timestamp: the chat circuit carries
        // nothing, so this is 800 ms of clock with no traffic on either side.
        let t_pump = Instant::now();
        chat.drive(Duration::from_millis(800))
            .await
            .expect("the chat pump");
        scan(&mut owner, &mut chat, &mut rezzed).expect("the scan reads");
        let recorded = rezzed[0]
            .owner_kill_ms
            .expect("the kill was recorded on the owner's circuit");
        let bound = t_pump.duration_since(t_set).as_millis() as u64;
        assert_eq!(rezzed[0].owner_kills, 1, "one kill datagram was sent");
        assert!(
            recorded <= bound,
            "the kill was timestamped {recorded} ms after the flag packet, but it had arrived within the first {bound} ms: the pump of the other circuit moved the timestamp"
        );
    }

    /// Clearing the temporary bit does not overwrite the start of the measured
    /// lifetime. The pin stamps expiry when the bit goes on (`AddFlag`,
    /// `SceneObjectPart.cs` 2158-2170 at Pin10) and `RemFlag` writes nothing to
    /// it (3207-3210), so the recorded `kill_ms` — and with it the window the
    /// comparator judges — is measured from the set. The 1000 ms gap between
    /// the two edits separates the two candidate anchors by far more than the
    /// probe's own scheduling noise: with the clear moving the anchor, the
    /// recorded figure comes in near zero, the size of the wait loop that
    /// follows the clear, and the assertion fails.
    #[tokio::test]
    async fn the_clear_does_not_move_the_start_of_the_measured_lifetime() {
        tokio::time::timeout(PROBE_DEADLINE, probe_b())
            .await
            .expect("the second probe finished inside its deadline")
    }

    async fn probe_b() {
        let (mut owner, mut chat, region, _dummy) = probe_scaffolding().await;
        owner
            .drive(Duration::from_millis(300))
            .await
            .expect("the settle drive");
        let mut rezzed = vec![probe_rez()];
        edit_flag(&mut owner, &mut chat, &mut rezzed, 0, true)
            .await
            .expect("the set edit echoes");
        tokio::time::sleep(Duration::from_millis(PROBE_GAP_MS)).await;
        edit_flag(&mut owner, &mut chat, &mut rezzed, 0, false)
            .await
            .expect("the clear edit echoes");
        let before = owner.received();
        region
            .kill
            .send(rezzed[0].owner_local)
            .expect("the command reaches the region");
        let deadline = Instant::now() + Duration::from_secs(5);
        while owner.received() == before && Instant::now() < deadline {
            owner
                .drive(Duration::from_millis(20))
                .await
                .expect("the owner drives");
        }
        assert!(
            owner.received() > before,
            "the region's kill never arrived on the owner's circuit"
        );
        scan(&mut owner, &mut chat, &mut rezzed).expect("the scan reads");
        let recorded = rezzed[0]
            .owner_kill_ms
            .expect("the kill was recorded on the owner's circuit");
        assert!(
            recorded >= PROBE_GAP_MS,
            "the kill was recorded {recorded} ms after the anchor, but the anchor survived a {PROBE_GAP_MS} ms gap between the set and the clear: the clear moved the start of the measured lifetime"
        );
    }

    fn fixture_rez(key: &'static str, full_id: Uuid, owner_local: u32, chat_local: u32) -> Rez {
        Rez {
            key,
            full_id,
            owner_local,
            chat_local,
            word: 0x2000_0008,
            after_set: Some(0x2000_0009),
            after_clear: None,
            pending: None,
            clearing: false,
            set_at: None,
            asked: key == "b",
            answered: None,
            owner_kill_ms: Some(60_100),
            chat_kill_ms: Some(60_140),
            owner_kills: 2,
            chat_kills: 2,
        }
    }
}
