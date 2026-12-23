// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q484b's three names through the scene door a production call takes, and the
//! two bounds on the account leg's queue.
//!
//! `fixtures/script-oracle/name-requests.txt` is the pin's recording of these
//! three calls at `7dbaf74dd6` — five sections and 24 scripts — and the replay
//! of it that compares every line is **not** written yet: the `primwide`
//! section's three lines are in the pin's own order, because the pin raises the
//! `dataserver` event inside the call (`LSLSystemAPI.cs` 4907's own comment
//! says so) while Ferroan's key answer goes back first and the event rides the
//! frame's fan-out afterwards. `docs/found/Q484b.md` records that deferral and
//! the adjudication it waits on.
//!
//! What is here instead are the legs of the other four sections that the
//! recording's pass depends on, each one a case the recording carries and each
//! one driven through `Request::ScriptScene` — the shape the bridge posts and
//! the region start's own drive reaches — rather than through a script, because
//! the leg under test is the frame's and not the engine's:
//!
//! * `llName2Key`'s in-region scan and its case fold, over the four spellings
//!   the `region` section records (`Nora Present`, `nora pReSeNt`,
//!   `Nora.Present`, `"  Nora   Present  "`) and over the non-ASCII pair the
//!   `nonascii` section records, which is what tells the tree's
//!   `dotnet_lower_invariant` fold from `eq_ignore_ascii_case`;
//! * the scan's split, whose remainder the `region` section records
//!   verbatim (`"Nora Present Extra"` asks the account for `"Present Extra"`);
//! * the `"Resident"` default a one-part name answers (5175), which the
//!   `account` section records as `name2key_default_resident`;
//! * the scan's skip of a child agent (5181) and the two requests' own
//!   `!sp.IsChildAgent` test (4910), which is the child leg's whole difference
//!   from the presence leg's;
//! * TB408's separator-only name, which the pin raises on and this row refuses.
//!
//! The ids and the words are `tools/script-oracle/Sets/NameRequests.cs`'s own
//! (85-110), so a regenerated recording and this file fail together rather than
//! drift apart.
//!
//! # The account leg's two bounds
//!
//! `region.account-lookup-jobs` bounds the queue at [`ACCOUNT_JOBS`] and is
//! **not reachable** through these doors. The route holds [`NAME_REQUEST_PLACES`]
//! places for the two requests and at most one parked `llName2Key` reply, and
//! the frame holds the queue's receiver, so seven jobs is the most it can hold
//! against a depth of 16 — `region.name-request-places` refuses at 23 requests
//! and reports first. `docs/limits/region.account-lookup-jobs.md` carries that
//! arithmetic. The two tests at the end witness what the bound can be witnessed
//! to do from here: the ceiling, and that a closed queue is not this bound and
//! reports nothing on it. A test that reached the full branch would have to
//! stage a state no production route produces, which is the error the
//! `async-cap` replay's `parked` line was left unmatched rather than matched
//! against a counter that could not fail.

use super::notecard_replay::{notecard_config, notecard_frame, script_row};
use super::*;
use crate::name_requests::{
    ACCOUNT_JOBS, AccountAnswer, AccountFuture, AccountJob, AccountNames, AccountQuery,
    NAME_REQUEST_PLACES, NAME_REQUEST_WAITING,
};
use ferroan_scripting::{SceneArgs, SessionId};
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};

/// The longest the replay waits for the frame's answer to a scene call. The
/// frame is a loop like every other replay's in this folder and nothing here
/// drives a script, so the wait is for the loop and not for an engine.
const NR_WAIT: Duration = Duration::from_secs(30);

/// The polling interval while a job is waited for on the test's own thread.
const NR_TICK: Duration = Duration::from_millis(5);

/// The ids `tools/script-oracle/Sets/NameRequests.cs` pins at 85-97: the root
/// resident, the child, the script's own prim, the stranger in no scene, the
/// non-ASCII resident and the two seeded accounts' principal ids. The owner is
/// the one every harness shares (`Program.cs`'s `Owner`); the item is this
/// fixture's own, because the oracle's harness rezzes on an item and asset pair
/// it never records (`SchedulerHarness.cs` 311-319) and no leg here reads it
/// but the fan-out's asker.
const NR_OWNER: u128 = 0x0000_0000_0000_0000_0000_0000_0000_2222;
const NR_RESIDENT: u128 = 0x0000_0000_0000_0000_0000_0000_4840_0011;
const NR_CHILD: u128 = 0x0000_0000_0000_0000_0000_0000_4840_0012;
const NR_PRIM: u128 = 0x0000_0000_0000_0000_0000_0000_4840_0013;
const NR_STRANGER: u128 = 0x0000_0000_0000_0000_0000_0000_4840_0014;
const NR_NON_ASCII: u128 = 0x0000_0000_0000_0000_0000_0000_4840_0015;
const NR_ACCOUNT: u128 = 0x0000_0000_0000_0000_0000_0000_4840_0016;
const NR_RESIDENT_ACCOUNT: u128 = 0x0000_0000_0000_0000_0000_0000_4840_0017;
const NR_ITEM: u128 = 0x0000_0000_0000_0000_0000_0000_4841_0001;

/// The words the same file pins at 101-110, and the prim's own name at 112.
const NR_RESIDENT_FIRST: &str = "Nora";
const NR_RESIDENT_LAST: &str = "Present";
const NR_CHILD_FIRST: &str = "Cal";
const NR_CHILD_LAST: &str = "Child";
const NR_NON_ASCII_FIRST: &str = "Ærø";
const NR_NON_ASCII_LAST: &str = "Lund";
const NR_RESIDENT_ACCOUNT_FIRST: &str = "Lane";
/// The last name 5175 answers for a name with no second part.
const NR_RESIDENT_DEFAULT_LAST: &str = "Resident";
const NR_PRIM_NAME: &str = "NameRequestsPrim";

/// The zero key, as the pin's `UUID.Zero` formats and as the recording writes
/// it: `name2key_remainder`, `name2key_child`, `name2key_account_unknown` and
/// the two refusals' answers are all this.
const NR_ZERO: &str = "00000000-0000-0000-0000-000000000000";

/// The pause the pin's `SysReturn` leaves on the call at 4905.
const NR_SLEEP_MS: u32 = 100;

// ── The reach ────────────────────────────────────────────────────────────────

/// The pin's `World.UserAccountService` for the two lookups this row reads —
/// `GetUserAccount(scopeID, agent)` at `LSLSystemAPI.cs` 4916 and
/// `GetUserAccount(scopeID, firstName, lastName)` at 5189-5190, both at Pin10
/// `7dbaf74dd6`. The answer comes from the table the test gives it, and a pair
/// the table does not carry answers `None` — the null account, which is the
/// pin's own answer for a missing service, an account the service does not hold
/// and a lookup that failed (`UserAccountServicesConnector.cs` 382-398).
///
/// The table is why the answers below are the recording's and not a literal
/// written beside the assertion: [`nr_run_worker`] takes the job the frame
/// posted, asks this reach the query the job carries and posts back what the
/// reach answers, so the pinned principal id a case asserts is the id the
/// oracle's `name2key_default_resident` and `name2key_account` lines carry.
struct RecordingReach {
    by_name: Vec<(String, String, Option<Uuid>)>,
}

impl RecordingReach {
    fn new() -> Self {
        Self {
            by_name: Vec::new(),
        }
    }

    /// One account `GetUserAccount(scopeID, first, last)` answers, by the two
    /// words exactly as the frame split them.
    fn with_name(mut self, first: &str, last: &str, key: Option<u128>) -> Self {
        self.by_name
            .push((first.to_owned(), last.to_owned(), key.map(Uuid::from_u128)));
        self
    }
}

impl AccountNames for RecordingReach {
    /// `GetUserAccount(scopeID, agent)`, the two requests' account leg. It
    /// answers the null account for every key: that answer rides the prim-wide
    /// fan-out (`PhloxEngine.cs` 2137-2163) and the door this rig drives holds
    /// the asker's prim and no script to post it to, so there is nothing for a
    /// name to be delivered through. What the child leg's case witnesses is the
    /// job the frame posted, and the job carries the key.
    fn name_by_key(
        &self,
        _scope: Uuid,
        _agent: Uuid,
    ) -> AccountFuture<'_, Option<(String, String)>> {
        Box::pin(async move { None })
    }

    fn key_by_name(
        &self,
        _scope: Uuid,
        first: &str,
        last: &str,
    ) -> AccountFuture<'_, Option<Uuid>> {
        let answer = self
            .by_name
            .iter()
            .find(|(word_first, word_last, _)| word_first == first && word_last == last)
            .and_then(|(_, _, key)| *key);
        Box::pin(async move { answer })
    }
}

// ── The rig ──────────────────────────────────────────────────────────────────

/// The asker's prim: one part carrying the one script item, with the uuid and
/// the name the oracle's own scene gives it. `link_num` is set because the
/// fan-out's prim is the part's local id and the store keys it by link.
fn nr_part() -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(NR_PRIM);
    part.link_num = 1;
    part.name = NR_PRIM_NAME.to_owned();
    part.owner_id = Uuid::from_u128(NR_OWNER);
    part.items.push(script_row(NR_ITEM, "name-requests"));
    part
}

/// A frame holding that prim, with the reach installed and **the account inbox
/// left where it is**. The frame holds the queue's receiver
/// (`Scene::_account_hold`), so an inbox this test never takes leaves the queue
/// open and undrained: that is the state the ceiling arithmetic in
/// `docs/limits/region.account-lookup-jobs.md` is about, and a test that took
/// the inbox and dropped it would be watching the closed queue instead.
fn nr_scene(reach: &Arc<RecordingReach>) -> TerrainFrame {
    let frame = notecard_frame(notecard_config(""), vec![nr_part()]);
    let names: Arc<dyn AccountNames> = {
        let concrete: Arc<RecordingReach> = Arc::clone(reach);
        concrete
    };
    frame
        .set_account_names(Some(names))
        .expect("the reach installs")
        .blocking_wait()
        .expect("the reach is installed");
    frame
}

/// One resident in the frame's presence map, root or child, from the pinned key
/// and the pinned two words. This is the rig `frame_names_replay.rs` runs for
/// Q484a's three getters and the same three calls: the attach with the look
/// whose two words are the presence's `Name`, `ScenePresence.cs` 1200-1202
/// formatting first and last, the login, and — for the child — the frame's own
/// child mark, which is the state `SceneHelpers.AddChildScenePresence` leaves
/// the presence in at the pin (`SceneHelpers.cs` 591-598).
///
/// The mark is read back here, before any call, because a case below cannot get
/// it from the answer: a child mark staged and never applied by the inbound
/// drain would turn every child case into a presence-leg case and leave them
/// green. `frame_names_replay.rs` records the same gap for Q484a's sections.
fn nr_seat(frame: &TerrainFrame, agent: u128, first: &str, last: &str, child: bool) {
    let agent = Uuid::from_u128(agent);
    let feed = frame.new_feed();
    let link = ViewerLink {
        feed: Arc::clone(&feed),
        seeds_sent: Arc::new(AtomicBool::new(false)),
        circuit_open: Arc::new(AtomicBool::new(true)),
        look: Arc::new(AvatarLook {
            first_name: first.to_owned(),
            last_name: last.to_owned(),
            title: String::new(),
            visual_params: vec![1, 2, 3],
            texture: vec![4, 5],
            height: 1.9,
            hover: 0.0,
        }),
        teleport_flags: 1 << 7,
        rights: DeleteRights::default(),
        viewer_god: false,
    };
    frame.attach(agent, link).unwrap().blocking_wait().unwrap();
    login(frame, agent, pose_at([14.5, 40.0, 23.0]));
    wait_frames(frame, 1);
    if child {
        frame.set_child(agent, true).unwrap();
        wait_frames(frame, 2);
    }
    let seated = frame
        .seated(agent)
        .unwrap()
        .blocking_wait()
        .unwrap()
        .map(|seat| seat.child);
    assert_eq!(
        seated,
        Some(child),
        "the presence the region holds for {} is not the {} these cases name, \
         and `None` is the region holding no such presence at all",
        agent,
        if child { "child agent" } else { "root agent" }
    );
}

/// One scene call on the frame's request channel and the answer the frame's
/// loop gave — the shape the bridge posts, the rig `remote_load_replay.rs`
/// runs. The asker is the prim's one script item, so the fan-out's asker and
/// the job's part are both the frame's own and a case can assert either.
fn nr_call(frame: &TerrainFrame, func: i32, texts: Vec<Vec<u8>>) -> SceneAnswer {
    let (tx, rx) = std::sync::mpsc::channel();
    nr_post(frame, func, texts, tx);
    rx.recv_timeout(NR_WAIT).expect("the frame did not answer")
}

/// The same call with its reply channel handed back untaken, for the one case
/// that parks its reply: `llName2Key`'s account fallback takes the sender out
/// of the scene reply slot, so the frame answers nothing here and the script
/// thread's wait ends when the worker's answer lands
/// (`Defer` parks the script in `Syscall`, `SyscallShim.cs` 1145-1150 at
/// Pin10). The test reads the job off the inbox, answers it, and only then
/// waits on the channel.
fn nr_call_parked(frame: &TerrainFrame, func: i32, texts: Vec<Vec<u8>>) -> Receiver<SceneAnswer> {
    let (tx, rx) = std::sync::mpsc::channel();
    nr_post(frame, func, texts, tx);
    rx
}

fn nr_post(frame: &TerrainFrame, func: i32, texts: Vec<Vec<u8>>, reply: Sender<SceneAnswer>) {
    frame
        .request(Request::ScriptScene {
            call: SceneCall {
                func,
                session: SessionId::Item(Uuid::nil()),
                owner: SceneOwner::Part(Uuid::from_u128(NR_PRIM)),
                item: Some(Uuid::from_u128(NR_ITEM)),
                args: SceneArgs {
                    texts,
                    ints: Vec::new(),
                    ..SceneArgs::default()
                },
            },
            reply,
        })
        .expect("the frame is running");
}

/// The key the frame's own door gives a call, as the pin's `UUID.TryParse` at
/// 4902 reads it: the hyphenated 36 characters `omv_uuid_parsed` accepts.
fn nr_key_text(agent: u128) -> Vec<u8> {
    Uuid::from_u128(agent).to_string().into_bytes()
}

/// The frame's answer to a request that owes its key: 4905's `SysReturn` pause
/// and a query key that is not the zero key. Every leg of the request carries
/// this shape, so a case that asserts it and nothing else is asserting that the
/// key went back — which is the whole of what the pin owes before it looks
/// anything up — and the case's own leg is what the job count beside it says.
fn nr_assert_owed_key(answer: SceneAnswer, what: &str) {
    match answer {
        SceneAnswer::ValueDelayed {
            value: SceneValue::Key(key),
            sleep_ms,
            shout: None,
        } => {
            assert_eq!(
                sleep_ms, NR_SLEEP_MS,
                "the {what} answer did not carry the pin's 100 ms at 4905"
            );
            let text = String::from_utf8_lossy(&key);
            let parsed = Uuid::parse_str(&text)
                .unwrap_or_else(|error| panic!("the {what} answer's key is not a key: {error}"));
            assert_ne!(
                parsed,
                Uuid::nil(),
                "the {what} answer drew no query: 4902's parse refusal is the \
                 only arm that answers the zero key, and this case parses"
            );
        }
        other => panic!("the {what} answer is not the owed key: {other:?}"),
    }
}

/// The key the frame answered for an `llName2Key` call, as text.
fn nr_assert_answered_key(answer: SceneAnswer, want: &str, what: &str) {
    match answer {
        SceneAnswer::Value(SceneValue::Key(key)) => {
            assert_eq!(String::from_utf8_lossy(&key), want, "llName2Key({what})")
        }
        other => panic!("llName2Key({what}) did not answer a key: {other:?}"),
    }
}

/// The next job off the inbox, waiting for the frame's loop to reach the call
/// that posted it. [`AccountInbox::try_recv`] exists for exactly this: the
/// region's worker awaits `recv`, and a replay on the test's own thread must
/// have an empty queue answer rather than block it.
fn nr_job(inbox: &mut crate::name_requests::AccountInbox, what: &str) -> AccountJob {
    let deadline = Instant::now() + NR_WAIT;
    loop {
        match inbox.try_recv() {
            Ok(job) => return job,
            Err(tokio::sync::mpsc::error::TryRecvError::Disconnected) => {
                panic!("the account queue closed before the {what} job arrived")
            }
            Err(tokio::sync::mpsc::error::TryRecvError::Empty) => {
                assert!(
                    Instant::now() < deadline,
                    "no {what} job arrived on the account queue"
                );
                std::thread::sleep(NR_TICK);
            }
        }
    }
}

/// One future driven to completion on a current-thread runtime of the test's
/// own. The reach answers a boxed future because the trait is object-safe for
/// the `Arc<dyn AccountNames>` the frame holds and the region's worker is an
/// async task over the region's client; this door has neither, and the future
/// is `ready` the moment it is built, so what this drives is the shape and not
/// a wait.
fn nr_block<F: std::future::Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("the test builds a runtime to run the reach's future")
        .block_on(future)
}

/// The region's account worker's half of the round trip, run here because the
/// worker is another crate's (`crates/ferroan-region/src/account_drive.rs`) and
/// this door is the frame's: take the job the frame posted, ask the reach the
/// query the job carries, and post the answer back the way the worker does.
///
/// What this witnesses is the frame's half — the job it posted, and the reply it
/// parked and answered — and the reach's table is the answer's source, so the
/// principal id a case asserts comes from the recording's line and not from a
/// literal written beside the assertion.
fn nr_run_worker(
    frame: &TerrainFrame,
    reach: &RecordingReach,
    inbox: &mut crate::name_requests::AccountInbox,
    what: &str,
) -> AccountJob {
    let job = nr_job(inbox, what);
    let answer = match &job.query {
        AccountQuery::ByKey(agent) => {
            AccountAnswer::Name(nr_block(reach.name_by_key(job.scope, *agent)))
        }
        AccountQuery::ByName(first, last) => {
            AccountAnswer::Key(nr_block(reach.key_by_name(job.scope, first, last)))
        }
    };
    frame
        .account_resolved(job.clone(), answer)
        .expect("the frame takes the answer");
    job
}

/// This limit's refuse counter out of `ferroan_diag::metrics()`. The counter
/// increments on every hit, including the ones the rate limit suppresses the
/// line for, so it is the witness that does not depend on this test being the
/// first to report the id in the process; the two tests below read it as a
/// delta for the same reason.
fn nr_limit_hits(limit: &str) -> u64 {
    let prefix = format!("ferroan_limit_hits_total{{limit=\"{limit}\",action=\"refuse\"}} ");
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
        .unwrap_or(0)
}

// ── `llName2Key`: the in-region scan ─────────────────────────────────────────

/// The scan answers four presences inside the call and never reaches the
/// account: the recording's `name2key_avatar`, `name2key_case`, `name2key_dot`
/// and `name2key_spaces`, all four answered with the resident's own key and
/// none of them leaving a job on the queue.
///
/// The four spellings are the four readings of 5173's split and 5182-5183's
/// compare that the `region` section separates: the exact pair, the pair under
/// the invariant culture's case fold, the pair with `'.'` as its separator, and
/// the pair with the trim and the run of inner spaces the pin's `Trim()` and
/// `RemoveEmptyEntries` leave. A scan that compared the whole string, or that
/// used `eq_ignore_ascii_case`, or that split on `' '` alone, reddens here on
/// one of the four rather than on all four.
#[test]
fn the_scan_answers_a_present_resident_and_leaves_the_frame_alone() {
    let reach = Arc::new(RecordingReach::new());
    let frame = nr_scene(&reach);
    let mut inbox = frame.account_inbox().expect("the frame holds the inbox");
    nr_seat(
        &frame,
        NR_RESIDENT,
        NR_RESIDENT_FIRST,
        NR_RESIDENT_LAST,
        false,
    );

    for name in [
        "Nora Present",
        "nora pReSeNt",
        "Nora.Present",
        "  Nora   Present  ",
    ] {
        let answer = nr_call(&frame, SCENE_NAME2KEY, vec![name.as_bytes().to_vec()]);
        nr_assert_answered_key(
            answer,
            &Uuid::from_u128(NR_RESIDENT).to_string(),
            &format!("{name:?}"),
        );
    }

    // The queue is the witness that the scan answered inside the call, and it is
    // the only one available from this door: the reach is never called unless a
    // job reaches the worker, so reading it here would report the same absence
    // the queue reports and could not fail independently of it.
    assert!(
        inbox.try_recv().is_err(),
        "the scan left a job for the account worker: the four lines above are \
         5177-5186's fast path and 5188's fallback never runs for a presence \
         the scan finds"
    );
}

/// The scan skips a child agent (5181) and the lookup falls to the account,
/// which is the recording's `name2key_child`: the child is in the region, its
/// two words are the ones asked, and the answer is the zero key because the
/// oracle seeds no account for it.
///
/// The case is only worth running with the mark read back, and `nr_seat` reads
/// it back: a child that arrived as a root would answer the presence's own key
/// here and the assertion below would fail for the wrong reason.
#[test]
fn the_scan_skips_a_child_and_the_lookup_asks_the_account() {
    let reach = Arc::new(RecordingReach::new().with_name(NR_CHILD_FIRST, NR_CHILD_LAST, None));
    let frame = nr_scene(&reach);
    let mut inbox = frame.account_inbox().expect("the frame holds the inbox");
    nr_seat(&frame, NR_CHILD, NR_CHILD_FIRST, NR_CHILD_LAST, true);

    let rx = nr_call_parked(
        &frame,
        SCENE_NAME2KEY,
        vec![format!("{NR_CHILD_FIRST} {NR_CHILD_LAST}").into_bytes()],
    );
    let job = nr_run_worker(&frame, &reach, &mut inbox, "child lookup");
    assert_eq!(
        job.query,
        AccountQuery::ByName(NR_CHILD_FIRST.to_owned(), NR_CHILD_LAST.to_owned()),
        "the scan did not skip the child, or the split did not produce the two \
         words 5181 compares"
    );
    assert_eq!(
        job.query_id, [0; 16],
        "llName2Key draws no query: the pin's body returns a value and raises \
         no event (5169-5192), so nothing carries an id"
    );
    let answer = rx
        .recv_timeout(NR_WAIT)
        .expect("the parked reply was not answered");
    nr_assert_answered_key(answer, NR_ZERO, "Cal Child");
}

/// The non-ASCII pair the `nonascii` section records, in both spellings: the
/// scan's fold is the tree's reading of the pin's `InvariantCultureIgnoreCase`
/// and not `eq_ignore_ascii_case`, which would refuse both and send the lookup
/// to the account.
#[test]
fn the_scan_folds_a_non_ascii_name_under_the_invariant_comparison() {
    let reach = Arc::new(RecordingReach::new());
    let frame = nr_scene(&reach);
    let mut inbox = frame.account_inbox().expect("the frame holds the inbox");
    nr_seat(
        &frame,
        NR_NON_ASCII,
        NR_NON_ASCII_FIRST,
        NR_NON_ASCII_LAST,
        false,
    );

    for name in [
        format!("{NR_NON_ASCII_FIRST} {NR_NON_ASCII_LAST}"),
        "ærø LUND".to_owned(),
    ] {
        let answer = nr_call(&frame, SCENE_NAME2KEY, vec![name.clone().into_bytes()]);
        nr_assert_answered_key(answer, &Uuid::from_u128(NR_NON_ASCII).to_string(), &name);
    }
    assert!(
        inbox.try_recv().is_err(),
        "the non-ASCII scan left a job for the account worker"
    );
}

// ── `llName2Key`: the split, the default and the refusal ─────────────────────

/// The split takes the first separator as the end of the first part and
/// everything after it as the second part **verbatim**, separators and inner
/// spaces included — so `"Nora Present Extra"` asks the account for
/// `("Nora", "Present Extra")` and finds no account, which is the recording's
/// `name2key_remainder` answering the zero key.
///
/// The resident is seated for this case and the scan still does not answer: the
/// scan compares the two parts apart at 5182-5183 and `"Present Extra"` is not
/// `"Present"`, so the case says the remainder is compared and not matched on a
/// prefix.
#[test]
fn the_split_takes_the_remainder_verbatim_and_the_account_is_asked_for_it() {
    let reach = Arc::new(RecordingReach::new());
    let frame = nr_scene(&reach);
    let mut inbox = frame.account_inbox().expect("the frame holds the inbox");
    nr_seat(
        &frame,
        NR_RESIDENT,
        NR_RESIDENT_FIRST,
        NR_RESIDENT_LAST,
        false,
    );

    let rx = nr_call_parked(&frame, SCENE_NAME2KEY, vec![b"Nora Present Extra".to_vec()]);
    let job = nr_run_worker(&frame, &reach, &mut inbox, "remainder lookup");
    assert_eq!(
        job.query,
        AccountQuery::ByName("Nora".to_owned(), "Present Extra".to_owned()),
        "5173's split did not carry the remainder verbatim into the second part"
    );
    let answer = rx
        .recv_timeout(NR_WAIT)
        .expect("the parked reply was not answered");
    nr_assert_answered_key(answer, NR_ZERO, "Nora Present Extra");
}

/// A name with no second part answers `"Resident"` as its last (5175), and the
/// fallback is asked for that pair: the recording's `name2key_default_resident`
/// answers the seeded resident account's principal id.
///
/// Nothing is seated for this case, so the only way the pinned key can come
/// back is through the default and the fallback in that order — a scan match
/// would need a presence named `Lane Resident`, and a split without the default
/// would ask for `("Lane", "")`.
#[test]
fn a_one_part_name_answers_resident_as_its_last_and_the_account_answers_it() {
    let reach = Arc::new(RecordingReach::new().with_name(
        NR_RESIDENT_ACCOUNT_FIRST,
        NR_RESIDENT_DEFAULT_LAST,
        Some(NR_RESIDENT_ACCOUNT),
    ));
    let frame = nr_scene(&reach);
    let mut inbox = frame.account_inbox().expect("the frame holds the inbox");

    let rx = nr_call_parked(
        &frame,
        SCENE_NAME2KEY,
        vec![NR_RESIDENT_ACCOUNT_FIRST.as_bytes().to_vec()],
    );
    let job = nr_run_worker(&frame, &reach, &mut inbox, "default lookup");
    assert_eq!(
        job.query,
        AccountQuery::ByName(
            NR_RESIDENT_ACCOUNT_FIRST.to_owned(),
            NR_RESIDENT_DEFAULT_LAST.to_owned()
        ),
        "5175's default did not answer `Resident` for a name with one part"
    );
    let answer = rx
        .recv_timeout(NR_WAIT)
        .expect("the parked reply was not answered");
    nr_assert_answered_key(
        answer,
        &Uuid::from_u128(NR_RESIDENT_ACCOUNT).to_string(),
        "Lane",
    );
}

/// The `account` section's own fallback, in both of its readings: a name the
/// service holds, asked for the two words the split produced and answered the
/// seeded account's principal id — the recording's `name2key_account`, which
/// answers `…48400016` — and a name the service does not hold, which the null
/// account answers with the zero key, as `name2key_account_unknown` records.
///
/// The second case is the table's absence and not an entry: a pair the reach
/// does not carry answers `None`, which is the same answer the pin's connector
/// gives for a lookup that failed (`UserAccountServicesConnector.cs` 382-398).
#[test]
fn the_fallback_answers_the_seeded_accounts_principal_id() {
    let reach = Arc::new(RecordingReach::new().with_name("Ade", "Account", Some(NR_ACCOUNT)));
    let frame = nr_scene(&reach);
    let mut inbox = frame.account_inbox().expect("the frame holds the inbox");

    let rx = nr_call_parked(&frame, SCENE_NAME2KEY, vec![b"Ade Account".to_vec()]);
    let job = nr_run_worker(&frame, &reach, &mut inbox, "the account section's lookup");
    assert_eq!(
        job.query,
        AccountQuery::ByName("Ade".to_owned(), "Account".to_owned()),
        "5189-5190 was not asked for the split's two words"
    );
    let answer = rx
        .recv_timeout(NR_WAIT)
        .expect("the parked reply was not answered");
    nr_assert_answered_key(
        answer,
        &Uuid::from_u128(NR_ACCOUNT).to_string(),
        "Ade Account",
    );

    // The same reach, the same door, a name the service does not hold: the null
    // account's answer, which is also what 5191 gives for a principal id it
    // cannot parse.
    let rx = nr_call_parked(&frame, SCENE_NAME2KEY, vec![b"Nobody Here".to_vec()]);
    let job = nr_run_worker(&frame, &reach, &mut inbox, "the unknown lookup");
    assert_eq!(
        job.query,
        AccountQuery::ByName("Nobody".to_owned(), "Here".to_owned()),
        "the unknown name did not split into the two words 5182 compares"
    );
    let answer = rx
        .recv_timeout(NR_WAIT)
        .expect("the parked reply was not answered");
    nr_assert_answered_key(answer, NR_ZERO, "Nobody Here");
}

/// A parked call whose waiter is gone does not cost the region its fallback.
///
/// A first-pass review read `pending_name_reply` as never reclaimed, so that one
/// parked call whose session died would leave every later `llName2Key` answering
/// the zero key for the rest of the region's life. The slot is taken at
/// `scene_name_requests.rs` 545, before its `send`, so a send that fails because
/// the waiter is gone still clears it; and the job was already on the account
/// queue at 423 when the call parked, so the answer that lands has nothing to do
/// with the receiver's liveness. This test is that measurement: it drops the
/// receiver before the worker runs, and the next `llName2Key` through the same
/// door is answered the seeded principal id rather than `NR_ZERO`.
///
/// What is **not** reclaimed is a parked call whose answer never lands at all,
/// which leaves the slot set and later calls answering the zero key with the
/// warning at 402. That needs the region's own worker to abandon a job it had
/// already taken off the queue, which is shutdown
/// (`crates/ferroan-region/src/account_drive.rs` 26-31) and no route a script
/// reaches; `docs/found/Q484b.md` discloses it and this row does not change it,
/// because closing it would be a behaviour change the row does not ask for.
#[test]
fn a_parked_call_whose_waiter_is_gone_still_leaves_the_fallback_working() {
    let reach = Arc::new(RecordingReach::new().with_name("Ade", "Account", Some(NR_ACCOUNT)));
    let frame = nr_scene(&reach);
    let mut inbox = frame.account_inbox().expect("the frame holds the inbox");

    let rx = nr_call_parked(&frame, SCENE_NAME2KEY, vec![b"Ade Account".to_vec()]);
    // The session is killed while the call is parked: nobody reads the reply and
    // the frame's parked `send` at 552 fails on it.
    drop(rx);

    let job = nr_run_worker(&frame, &reach, &mut inbox, "the call whose waiter is gone");
    assert_eq!(
        job.query,
        AccountQuery::ByName("Ade".to_owned(), "Account".to_owned()),
        "5189-5190 was not asked for the split's two words"
    );

    // The slot is free again. The same name through the same door is asked of
    // the reach a second time and answered the recording's account id; a slot
    // that stayed set would answer `NR_ZERO` here and warn at 402 instead.
    let rx = nr_call_parked(&frame, SCENE_NAME2KEY, vec![b"Ade Account".to_vec()]);
    let job = nr_run_worker(&frame, &reach, &mut inbox, "the second call's lookup");
    assert_eq!(
        job.query,
        AccountQuery::ByName("Ade".to_owned(), "Account".to_owned()),
        "the second llName2Key did not reach the account queue: the parked slot \
         was never reclaimed"
    );
    let answer = rx
        .recv_timeout(NR_WAIT)
        .expect("the parked reply was not answered");
    nr_assert_answered_key(
        answer,
        &Uuid::from_u128(NR_ACCOUNT).to_string(),
        "Ade Account, asked after the first call's waiter went away",
    );
}

/// TB408: a name whose characters are all separators splits to nothing at
/// 5173-5174, the pin raises `IndexOutOfRangeException` on `parts[0]` and the
/// script stops there. This row refuses the call instead, and the refusal is
/// before the scan and before the fallback — no job and no lookup, for a
/// resident seated who would otherwise answer.
///
/// The bug and the pin's own bytes are in
/// `docs/tranquillity-bugs/tb408-llname2key-separator-only-name.md`; the
/// recording cannot carry the case, because the harness's run helper requires
/// every script to reach `Waiting` and to say every case and one the pin faults
/// does neither.
///
/// A name of nothing but **spaces** is not in that list and is not refused:
/// 5172's `IsNullOrWhiteSpace` answers the zero key first and the split never
/// runs, which is why TB408's own list drops the whitespace-only input. The two
/// halves are asserted here in one test because the ordering between them is
/// the finding — a guard that ran after the split would refuse `"  "` too.
#[test]
fn a_separator_only_name_is_refused_and_a_blank_one_answers_the_zero_key() {
    let reach = Arc::new(RecordingReach::new());
    let frame = nr_scene(&reach);
    let mut inbox = frame.account_inbox().expect("the frame holds the inbox");
    nr_seat(
        &frame,
        NR_RESIDENT,
        NR_RESIDENT_FIRST,
        NR_RESIDENT_LAST,
        false,
    );

    for name in [" . ", ".", "..", "  .  "] {
        let answer = nr_call(&frame, SCENE_NAME2KEY, vec![name.as_bytes().to_vec()]);
        assert!(
            matches!(answer, SceneAnswer::Failed(_)),
            "llName2Key({name:?}) answered {:?}, and the pin raises on it: its \
             characters are all separators, so 5173's split leaves no first part",
            answer
        );
    }
    for name in ["", "   ", "\t"] {
        let answer = nr_call(&frame, SCENE_NAME2KEY, vec![name.as_bytes().to_vec()]);
        nr_assert_answered_key(answer, NR_ZERO, &format!("{name:?}"));
    }
    assert!(
        inbox.try_recv().is_err(),
        "a refusal or a blank answer left a job for the account worker: 5172's \
         guard and the pin's raise at 5174 are both before 5189's lookup"
    );
}

// ── The two requests: the presence leg and the account leg ───────────────────

/// The presence leg (4909-4913) for a root the region holds: the key the call
/// owes at 4905 comes back and **no job leaves the frame**, for both requests —
/// `llRequestDisplayName` is the pin's one-line delegation at 4889-4892 and
/// shares the body whole, so the two ids answer the same. The recording's
/// `username_avatar` and `displayname_avatar` both say the resident's name and
/// the fan-out carries it; the fan-out needs a script to post to and this door
/// holds none, so what this case witnesses is the leg's other half — that the
/// account leg never ran.
#[test]
fn a_root_presence_answers_the_key_and_hands_the_worker_nothing() {
    let reach = Arc::new(RecordingReach::new());
    let frame = nr_scene(&reach);
    let mut inbox = frame.account_inbox().expect("the frame holds the inbox");
    nr_seat(
        &frame,
        NR_RESIDENT,
        NR_RESIDENT_FIRST,
        NR_RESIDENT_LAST,
        false,
    );

    for func in [SCENE_REQUEST_USERNAME, SCENE_REQUEST_DISPLAY_NAME] {
        let answer = nr_call(&frame, func, vec![nr_key_text(NR_RESIDENT)]);
        nr_assert_owed_key(answer, "a root presence's request");
    }

    assert!(
        inbox.try_recv().is_err(),
        "the presence leg left a job for the account worker: 4913 returns into \
         the owed key and the body at 4916 never runs"
    );
    let stats = frame.name_request_stats();
    assert_eq!(
        (stats.places, stats.waiters, stats.entered),
        (0, 0, 0),
        "the presence leg took a place under the cap it is not subject to"
    );
}

/// The account leg (4916-4928) for a child: 4910's `!sp.IsChildAgent` refuses
/// the presence the region holds, so the body runs the lookup and the job carries
/// the child's own key. This is the recording's `username_child`, which says the
/// owed key and raises no event because the oracle seeds no account for the
/// child.
///
/// The job is the witness the presence-leg case cannot be: the two legs answer
/// the same shape, and only the queue can tell them apart. `entered` counts the
/// job the frame handed the worker, so it reads 1 here and 0 above.
///
/// The two counters are read **before** the answer is posted below, and that
/// ordering is the case's and not a tidiness. `TerrainFrame::account_resolved`
/// posts `Request::AccountFetched` and the worker does not wait (`frame.rs`
/// 6316-6322), so the frame thread gives the place back on its own request loop
/// and a read taken after the post races it: 1 while the answer is still in
/// flight, 0 once it has landed. What this case witnesses is the take, and the
/// take is synchronous with the call — the body enqueues the job before it hands
/// back the key 4905 owes — so the read belongs beside it. The give-back is
/// witnessed where it cannot race, by `name_requests_async_cap_replay.rs`, which
/// waits for the cap to drain instead of reading it once.
#[test]
fn a_child_presence_falls_to_the_account_and_hands_the_worker_its_key() {
    let reach = Arc::new(RecordingReach::new());
    let frame = nr_scene(&reach);
    let mut inbox = frame.account_inbox().expect("the frame holds the inbox");
    nr_seat(&frame, NR_CHILD, NR_CHILD_FIRST, NR_CHILD_LAST, true);

    let answer = nr_call(&frame, SCENE_REQUEST_USERNAME, vec![nr_key_text(NR_CHILD)]);
    nr_assert_owed_key(answer, "a child presence's request");

    // Read before the post at the foot of this case, for the reason the doc
    // above gives: past it the place is already on its way back.
    let stats = frame.name_request_stats();
    assert_eq!(
        (stats.places, stats.entered),
        (1, 1),
        "the account leg took neither a place nor a count"
    );

    let job = nr_run_worker(&frame, &reach, &mut inbox, "the child's lookup");
    assert_eq!(
        job.query,
        AccountQuery::ByKey(Uuid::from_u128(NR_CHILD)),
        "4910 did not refuse the child, or the account leg asked for another key"
    );
    assert_eq!(
        job.part,
        frame
            .local_id_of_uuid(Uuid::from_u128(NR_PRIM))
            .expect("the prim the call named is in the region"),
        "the job's prim is not the asker's, so the fan-out would post it to \
         another prim"
    );
    assert_eq!(
        job.asker,
        Uuid::from_u128(NR_ITEM),
        "the job's asker is not the calling script, so the fan-out would mark \
         every script of the prim as answering another script's query"
    );
}

// ── The two bounds on the account queue ──────────────────────────────────────

/// The ceiling, and the reason `region.account-lookup-jobs` reports nothing
/// here: no presence is seated, so every ask runs the account leg; the cap holds
/// [`NAME_REQUEST_PLACES`] and [`NAME_REQUEST_WAITING`] wait behind it; and the
/// 23rd ask is refused on `region.name-request-places` — while the account
/// queue, [`ACCOUNT_JOBS`] deep, holds at most [`NAME_REQUEST_PLACES`] jobs and
/// never reports.
///
/// This is the bound the first-pass review of this row asked about, witnessed
/// from the side it can be witnessed from. The full branch of
/// `Scene::name_offer` needs eight more jobs on a queue the route can hold seven
/// of, and the only way to stage that is a state no production door produces:
/// the places cap, the one parked `llName2Key` reply and the frame's own hold on
/// the receiver between them. `docs/limits/region.account-lookup-jobs.md`
/// carries the arithmetic and says the bound stays for the depth every other
/// region worker queue carries.
#[test]
fn the_places_cap_bounds_the_queue_well_before_the_account_bound() {
    let reach = Arc::new(RecordingReach::new());
    let frame = nr_scene(&reach);
    let before_account = nr_limit_hits(ferroan_diag::REGION_ACCOUNT_LOOKUP_JOBS);
    let before_places = nr_limit_hits(ferroan_diag::REGION_NAME_REQUEST_PLACES);

    let asks = NAME_REQUEST_PLACES + NAME_REQUEST_WAITING + 1;
    for index in 0..asks {
        // Keys of this fixture's own: the cap counts requests and not identities,
        // no presence is seated for one of them to match, and the oracle pins no
        // id past the stranger's.
        let answer = nr_call(
            &frame,
            SCENE_REQUEST_USERNAME,
            vec![format!("00000000-0000-0000-0000-{index:012x}").into_bytes()],
        );
        nr_assert_owed_key(answer, &format!("ask {index}"));
    }

    let stats = frame.name_request_stats();
    assert_eq!(
        (stats.places, stats.waiters),
        (NAME_REQUEST_PLACES, NAME_REQUEST_WAITING),
        "the cap did not hold its places and its whole waiting queue"
    );
    assert_eq!(
        stats.entered, NAME_REQUEST_PLACES,
        "the frame handed the account worker {} lookups, not the {} the cap holds",
        stats.entered, NAME_REQUEST_PLACES
    );
    assert!(
        stats.entered < ACCOUNT_JOBS,
        "the queue holds {} of its {} jobs, so `region.account-lookup-jobs` \
         has no hit to report at this depth",
        stats.entered,
        ACCOUNT_JOBS
    );
    assert_eq!(
        nr_limit_hits(ferroan_diag::REGION_ACCOUNT_LOOKUP_JOBS),
        before_account,
        "the account queue reported a bound it never reached"
    );
    assert_eq!(
        nr_limit_hits(ferroan_diag::REGION_NAME_REQUEST_PLACES),
        before_places + 1,
        "the 23rd ask is the one past the cap, and it is the one that reports"
    );
}

/// A closed queue is not this bound. The inbox taken and dropped leaves no
/// receiver, which is the state the limits row names — no account worker holds
/// the queue — and both routes answer what a missing account answers: the
/// request keeps the key its 100 ms already owes and raises no event (4924-4925),
/// and `llName2Key` answers the zero key. Neither reports on
/// `region.account-lookup-jobs`, which is the split the review's second finding
/// asked for: the old `Err(_)` arm collapsed the full and the closed outcomes
/// into one report and one line, and the closed outcome is not a bound.
#[test]
fn a_closed_queue_answers_like_a_missing_account_and_reports_no_bound() {
    let reach = Arc::new(RecordingReach::new());
    let frame = nr_scene(&reach);
    let before_account = nr_limit_hits(ferroan_diag::REGION_ACCOUNT_LOOKUP_JOBS);

    // The frame holds the queue's receiver until a worker takes it; taking it
    // here and dropping it is the region having no account worker.
    drop(frame.account_inbox().expect("the frame holds the inbox"));

    let answer = nr_call(
        &frame,
        SCENE_REQUEST_USERNAME,
        vec![nr_key_text(NR_STRANGER)],
    );
    nr_assert_owed_key(answer, "a request with no account worker");

    let rx = nr_call_parked(&frame, SCENE_NAME2KEY, vec![b"Zed Unknown".to_vec()]);
    let answer = rx
        .recv_timeout(NR_WAIT)
        .expect("the parked reply was not answered");
    nr_assert_answered_key(answer, NR_ZERO, "Zed Unknown");

    assert_eq!(
        nr_limit_hits(ferroan_diag::REGION_ACCOUNT_LOOKUP_JOBS),
        before_account,
        "the closed queue reported `region.account-lookup-jobs`, and a queue \
         with no worker is not that bound: the limits row says so"
    );
    let stats = frame.name_request_stats();
    assert_eq!(
        (stats.places, stats.waiters, stats.entered),
        (0, 0, 0),
        "a lookup the queue did not take left the cap holding a place that no \
         answer will ever give back"
    );
}
