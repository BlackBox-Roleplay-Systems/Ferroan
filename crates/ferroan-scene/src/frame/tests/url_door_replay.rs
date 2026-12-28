// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q844a's URL door through the frame: the region's source installed on the
//! frame, a start that boxes its session's bridge over it, and the engine's
//! four URL calls reaching that bridge (`UrlModule.cs` 223-456 through the
//! executor's `url_request`, P4.F3.9).
//!
//! The stub source and host stand in for the region's
//! `ferroan_region::url_host::RegionUrlSource` and `ScriptUrlHost`, which this
//! crate cannot name — the dependency runs the other way — and what they leave
//! unmeasured is exactly the wiring this run measures. Four things can be wrong
//! between the region and the engine's call, and each reddens here:
//!
//!   - the source never reaches the scene (`TerrainFrame::set_url_source`'s
//!     request, its arm and `Scene::url_source`), which the no-source run
//!     catches by answering the pin's missing-module returns and the installed
//!     run catches by answering something else at all;
//!   - the start boxes no bridge (`Scene::url_bridge`'s read and
//!     `decide_async`'s URL slot), which is the same pair of answers;
//!   - the seat is built over the wrong ids — the pin reads `hostID = host.UUID`
//!     off the part the script runs in and `groupID = host.ParentGroup.UUID`
//!     off the **root** (`UrlModule.cs` 243-248, `SceneObjectGroup.cs`
//!     2033-2036), and the frame holds one linkset whose root and member are
//!     two different UUIDs, so a seat that swapped them or carried the part for
//!     both reads off here;
//!   - the bridge the engine holds is not the one the source boxed, which the
//!     free count catching the grant between its two readings shows.
//!
//! The script and the three say lines are the oracle's own shape
//! (`tools/script-oracle/Sets/Url.cs`'s `UrlScript`, the `free0`/`req`/`free1`
//! readings), and the missing-module answers are the pin's
//! (`LSLSystemAPI.cs` 15396, 15420: `UUID.Zero.ToString()` and `0`). The
//! recording that proves the module's own behaviour against the pin stays
//! `fixtures/script-oracle/url.txt`, replayed by
//! `crates/ferroan-region/tests/url_calls.rs`; this run is the frame's half of
//! the same row and carries no fixture of its own.

use super::*;
use ferroan_scripting::{RegionNote, UrlHost, UrlHostSource, UrlRequestAnswer, UrlSeat};

/// The root's UUID, the member's, the item's and the owner's, beside every
/// other run's ids so no two runs' items collide.
const URL_DOOR_ROOT: u128 = 84401;
const URL_DOOR_MEMBER: u128 = 84402;
const URL_DOOR_ITEM: u128 = 84403;
const URL_DOOR_OWNER: u128 = 84404;

/// The code the stub host answers. A UUID's shape because the engine pushes the
/// grant's key as the engine's own uuid value (`executor.cpp`'s `url_request`,
/// which notes a plain string would fault the compiler's key-in-condition
/// rule), and the pin's `llRequestURL` returns `reqID.ToString()`
/// (`LSLSystemAPI.cs` 15393-15400).
const URL_DOOR_CODE: &str = "0b1c0ded-0000-4000-8000-000000000001";

/// The free count the stub host starts at. The pin's `GetFreeUrls` is the total
/// minus the map's count (`UrlModule.cs` 453-456), and the stub keeps the same
/// relation by counting the grants it has answered.
const URL_DOOR_FREE: i32 = 3;

/// The stub region source: it records every seat the frame boxes a bridge over
/// and answers one bridge per seat, the two things this run reads.
struct RecordingUrlSource {
    seats: Mutex<Vec<UrlSeat>>,
}

impl UrlHostSource for RecordingUrlSource {
    fn host(&self, seat: UrlSeat) -> Option<Arc<dyn UrlHost>> {
        self.seats.lock().expect("the test's own lock").push(seat);
        Some(Arc::new(RecordingUrlHost {
            used: Mutex::new(0),
        }))
    }
}

/// The stub bridge: one code, and a free count that falls as the codes go out.
struct RecordingUrlHost {
    used: Mutex<i32>,
}

impl UrlHost for RecordingUrlHost {
    fn request(&self, _secure: bool) -> Result<UrlRequestAnswer, String> {
        let mut used = self.used.lock().expect("the test's own lock");
        *used += 1;
        Ok(UrlRequestAnswer {
            code: URL_DOOR_CODE.to_owned(),
            status: "URL_REQUEST_GRANTED".to_owned(),
            body: format!("http://localhost:9/lslhttp/{URL_DOOR_CODE}/"),
        })
    }

    fn free_urls(&self) -> i32 {
        URL_DOOR_FREE - *self.used.lock().expect("the test's own lock")
    }

    fn release(&self, _url: &str) {}
}

/// A frame holding one linkset: the root and one member, the item stored in the
/// member and the script run from there. The two are what tell the seat's `part`
/// and `group` apart; a frame with one part cannot, because the pin's two words
/// are the same UUID there.
fn url_door_frame() -> TerrainFrame {
    let mut root = crate::xml::blank_part();
    root.uuid = Uuid::from_u128(URL_DOOR_ROOT);
    root.owner_id = Uuid::from_u128(URL_DOOR_OWNER);
    root.local_id = 1;
    let mut member = crate::xml::blank_part();
    member.uuid = Uuid::from_u128(URL_DOOR_MEMBER);
    member.owner_id = Uuid::from_u128(URL_DOOR_OWNER);
    member.local_id = 2;
    member.link_num = 1;
    let mut stored = crate::xml::blank_item(1);
    stored.item_id = Uuid::from_u128(URL_DOOR_ITEM);
    stored.inv_type = INV_TYPE_LSL;
    stored.asset_type = ASSET_TYPE_LSL_TEXT;
    stored.running = true;
    member.items.push(stored);
    let config =
        Config::parse("[Startup]\nphysics = Jolt\n").expect("the test's own config parses");
    TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![root, member],
        }]),
        None,
        PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        config,
    )
    .expect("the frame opens")
}

/// The running member's script through the frame. The three readings are the
/// oracle's own shape: the free count before the grant, the grant's key, and
/// the free count after it — the last two of which only differ if the engine
/// reached the bridge the source boxed and not a second one.
const URL_DOOR_SCRIPT: &[u8] = b"default\n\
    {\n\
        state_entry()\n\
        {\n\
            llSay(0, \"free0 \" + (string)llGetFreeURLs());\n\
            key k1 = llRequestURL();\n\
            llSay(0, \"req \" + (string)k1);\n\
            llSay(0, \"free1 \" + (string)llGetFreeURLs());\n\
        }\n\
    }\n";

/// Starts the script and returns its three say lines, waiting for them the way
/// the fan-out run waits for its own: the sink's notes arrive a drive at a time
/// and the last can still be in flight.
///
/// One drive is not the whole run, and this handler spans three: P4.23 (Q275)
/// puts `ChatSleep` at the say (`executor.cpp`'s `ll_start_say` adds what
/// `LSLSystemAPI.cs` 257-261 at Pin10 adds, `ScriptSleep(15)`), so each `llSay`
/// parks the handler behind its 15 ms wake and the scheduler drives the rest —
/// the shape `position_replay.rs`'s `start_position_script` carries for a pause
/// of its own. `ran_state_entry` and `finished` are therefore that first drive's
/// readout and are asserted as such below; a drive the engine does not park
/// still reads `true` for both and loses nothing. What the three readings prove
/// unconditionally is that the handler ran to its end, the third leaving only
/// after the second's wake.
fn url_door_says(frame: &TerrainFrame) -> Vec<String> {
    let item = RegionScriptItem {
        item_id: Uuid::from_u128(URL_DOOR_ITEM),
        part_id: Uuid::from_u128(URL_DOOR_MEMBER),
        asset_id: Uuid::nil(),
    };
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(item, URL_DOOR_SCRIPT, true, sink, shipped_layout())
        .expect("the region start was accepted")
        .blocking_wait()
        .expect("the region start answered");
    let (first_says, ran_state_entry, finished) = match outcome {
        RegionScriptOutcome::Started {
            says,
            ran_state_entry,
            finished,
            ..
        } => (says, ran_state_entry, finished),
        other => panic!("the run did not start: {other:?}"),
    };
    assert!(
        ran_state_entry || !first_says.is_empty(),
        "state_entry did not run: the first drive left it unrun and said nothing"
    );
    if ran_state_entry {
        assert!(finished, "the region start did not finish");
    }
    let mut says: Vec<String> = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(30);
    while says.len() < 3 {
        while let Ok(note) = rx.try_recv() {
            if let RegionNote::Says(more) = note {
                for say in more {
                    says.push(String::from_utf8_lossy(&say.message).into_owned());
                }
            }
        }
        assert!(
            says.len() >= 3 || Instant::now() < deadline,
            "the run never said the three readings: {says:?}"
        );
        if says.len() < 3 {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    says
}

/// An installed source reaches the engine's calls: the grant runs, the free
/// count falls across it, and the seat the bridge was boxed over carries the
/// member as the part and the root as the group.
#[test]
fn an_installed_url_source_boxes_a_bridge_over_the_member_and_the_root() {
    let frame = url_door_frame();
    let source = Arc::new(RecordingUrlSource {
        seats: Mutex::new(Vec::new()),
    });
    frame
        .set_url_source(Arc::clone(&source) as Arc<dyn UrlHostSource>)
        .expect("the source was accepted")
        .blocking_wait()
        .expect("the install answered");

    let says = url_door_says(&frame);

    assert_eq!(
        says,
        vec![
            format!("free0 {URL_DOOR_FREE}"),
            format!("req {URL_DOOR_CODE}"),
            format!("free1 {}", URL_DOOR_FREE - 1),
        ],
        "the engine's calls did not reach the bridge the source boxed"
    );
    let seats = source.seats.lock().expect("the test's own lock");
    assert_eq!(
        seats.as_slice(),
        [UrlSeat {
            item: Uuid::from_u128(URL_DOOR_ITEM),
            part: Uuid::from_u128(URL_DOOR_MEMBER),
            group: Uuid::from_u128(URL_DOOR_ROOT),
        }],
        "the seat the bridge was boxed over is not the pin's three ids: the part \
         the script runs in is `hostID` and the root is `groupID`"
    );
}

/// A frame the region installed no source on answers the pin's missing-module
/// returns: `llRequestURL` and `llRequestSecureURL` give `UUID.Zero` and
/// `llGetFreeURLs` gives 0 (`LSLSystemAPI.cs` 15396, 15405, 15420), and no
/// seat is drawn because no bridge is.
#[test]
fn a_frame_with_no_url_source_answers_the_pins_missing_module_returns() {
    let frame = url_door_frame();
    let says = url_door_says(&frame);
    assert_eq!(
        says,
        vec![
            "free0 0".to_owned(),
            "req 00000000-0000-0000-0000-000000000000".to_owned(),
            "free1 0".to_owned(),
        ],
        "a frame with no source did not answer the pin's missing-module returns"
    );
}
