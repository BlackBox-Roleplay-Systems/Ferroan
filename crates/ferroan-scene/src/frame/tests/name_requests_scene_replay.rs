// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q484b's three names through the scene door a production call takes, and the
//! two bounds on the account leg's queue.
//!
//! `fixtures/script-oracle/name-requests.txt` is the pin's recording of these
//! three calls at `7dbaf74dd6` — five sections, 24 scripts and 30 said lines —
//! and the foot of this file replays it: each recorded script's own source, out
//! of `name-requests.lsl`, driven through the frame's start and read against the
//! slice of its section the case table gives it, line for line and in order.
//! `primwide`, the one section the tool runs with both of its scripts in the
//! prim, is compared in the pin's own order. The pin raises the `dataserver`
//! event inside the call (`LSLSystemAPI.cs` 4907's own comment says so); Ferroan
//! owes the key from the call and the event rides the prim's fan-out, and the two
//! land in the same order because the script the call parks is the asker and the
//! listener is not.
//!
//! A census fixes what the engine cannot drive: the recorded sources that
//! concatenate a key onto a string are refused at the parse, which
//! `docs/found/Q493.md` records as a gap in Ferroan's engine that needs a row of
//! its own. The replay drives every case the census leaves, which is the whole of
//! what this row's door answers.
//!
//! Above the replay are the legs of the scan the recording's pass depends on and
//! the engine cannot be driven through, each one a case the recording carries and
//! each one driven through `Request::ScriptScene` — the shape the bridge posts and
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
//! The ids and the words the legs above assert are
//! `tools/script-oracle/Sets/NameRequests.cs`'s own (85-110), so a regenerated
//! recording and this file fail together rather than drift apart. The replay
//! below reads its agents, its words and its lines out of the fixture instead.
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
    ACCOUNT_JOBS, AccountAnswer, AccountFacts, AccountFuture, AccountJob, AccountNames,
    AccountQuery, NAME_REQUEST_PLACES, NAME_REQUEST_WAITING,
};
use ferroan_scripting::{RegionNote, SceneArgs, SessionId};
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
    by_key: Vec<(u128, String, String)>,
}

impl RecordingReach {
    fn new() -> Self {
        Self {
            by_name: Vec::new(),
            by_key: Vec::new(),
        }
    }

    /// One account `GetUserAccount(scopeID, first, last)` answers, by the two
    /// words exactly as the frame split them.
    fn with_name(mut self, first: &str, last: &str, key: Option<u128>) -> Self {
        self.by_name
            .push((first.to_owned(), last.to_owned(), key.map(Uuid::from_u128)));
        self
    }

    /// One account `GetUserAccount(scopeID, agent)` answers, by the principal id.
    /// The recording's `account` section carries both halves of it — the key its
    /// `name2key_account` line answers and the words its `username_account` line
    /// raises — and [`nr_scene_of`] reads the pair out of the fixture rather than
    /// writing it here.
    fn with_key(mut self, agent: u128, first: &str, last: &str) -> Self {
        self.by_key.push((agent, first.to_owned(), last.to_owned()));
        self
    }
}

impl AccountNames for RecordingReach {
    /// `GetUserAccount(scopeID, agent)`, the two requests' account leg. It
    /// answers the null account for a key its table does not carry, which is the
    /// pin's answer for a missing service, an account the service does not hold
    /// and a lookup that failed (`UserAccountServicesConnector.cs` 382-398) —
    /// and the answer the recording's `username_zero`, `username_stranger` and
    /// `username_child` lines carry, each of which raises a key and no event.
    fn name_by_key(
        &self,
        _scope: Uuid,
        agent: Uuid,
    ) -> AccountFuture<'_, Option<(String, String)>> {
        let agent = agent.as_u128();
        let answer = self
            .by_key
            .iter()
            .find(|(key, _, _)| *key == agent)
            .map(|(_, first, last)| (first.clone(), last.clone()));
        Box::pin(async move { answer })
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

    /// `GetUserAccount(scopeID, agent)`'s cells, Q485's data codes' one call
    /// (16799-16800). No case in this file posts one — Q484b's scripts ask only
    /// the two forms above — so the arm the worker's match carries answers the
    /// null account, which is what the pin's connector answers for an account it
    /// does not hold. `agent_data_scene_replay.rs` carries the reach that does
    /// answer cells, for the recording that reads them back.
    fn facts_by_key(&self, _scope: Uuid, _agent: Uuid) -> AccountFuture<'_, Option<AccountFacts>> {
        Box::pin(async move { None })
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
    nr_scene_with(vec![nr_part()], reach)
}

/// The same frame over other prims: the `primwide` section's prim carries both
/// of its scripts, and the drive starts them in the order the section rez's
/// them.
fn nr_scene_with(parts: Vec<ObjectPart>, reach: &Arc<RecordingReach>) -> TerrainFrame {
    let frame = notecard_frame(notecard_config(""), parts);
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

/// The `primwide` section's prim: the two scripts the section rez's, each row
/// named as its script, because the fan-out's order is the pin's UTF-16 ordinal
/// sort over the names (`PhloxEngine.cs` 2137-2163).
fn nr_pair_part() -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(NR_PRIM);
    part.link_num = 1;
    part.name = NR_PRIM_NAME.to_owned();
    part.owner_id = Uuid::from_u128(NR_OWNER);
    part.items.push(script_row(NR_ITEM, "primwide_listen"));
    part.items.push(script_row(NR_ITEM + 1, "primwide_ask"));
    part
}

/// One resident in the frame's presence map, root or child, from the pinned key
/// and the pinned two words. This is the rig `frame_names_replay.rs` runs for
/// Q484a's three getters and the same three calls: the attach with the look
/// whose two words are the presence's `Name`, `ScenePresence.cs` 1200-1202
/// formatting first and last, the login, and then the flag the pin's rig stages
/// either way.
///
/// Both marks come from the same place. `SceneHelpers.AddScenePresence` walks
/// four stages and says of the last what it is for: "Stage 3: Complete the
/// entrance into the region. This converts the child agent into a root agent"
/// (`SceneHelpers.cs` 546-560) — `CompleteMovement` at 558, which reaches
/// `MakeRootAgent`'s `IsChildAgent = false` at `ScenePresence.cs` 1484. The
/// login pose alone is the earlier stage: the constructor sets the flag at 1185
/// and nothing clears it until movement completes, so `post_login` leaves a
/// child and this rig has to clear the flag for the root cases exactly as it
/// sets it for the child ones (`SceneHelpers.AddChildScenePresence`, 591-598).
///
/// The mark is read back here, before any call, because a case below cannot get
/// it from the answer: a mark staged and never applied by the inbound drain
/// would leave every case reading the other one's flag and green.
/// `frame_names_replay.rs` records the same gap for Q484a's sections.
fn nr_seat(frame: &TerrainFrame, agent: u128, first: &str, last: &str, child: bool) {
    let agent = Uuid::from_u128(agent);
    let feed = frame.new_feed();
    let link = ViewerLink {
        feed: Arc::clone(&feed),
        seeds_sent: Arc::new(AtomicBool::new(false)),
        circuit_open: Arc::new(AtomicBool::new(true)),
        look: Arc::new(AvatarLook {
            outfit: Default::default(),
            first_name: first.to_owned(),
            last_name: last.to_owned(),
            title: String::new(),
            visual_params: vec![1, 2, 3],
            texture: vec![4, 5],
            height: 1.9,
            hover: 0.0,
        }),
        teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
        rights: DeleteRights::default(),
        god: crate::GodController::default(),
    };
    frame.attach(agent, link).unwrap().blocking_wait().unwrap();
    login(frame, agent, pose_at([14.5, 40.0, 23.0]));
    wait_frames(frame, 1);
    frame.set_child(agent, child).unwrap();
    wait_frames(frame, 2);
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
        // Q485's two forms, answered the way the region's worker answers them
        // (`crates/ferroan-region/src/account_drive.rs`'s `lookup`): the data
        // codes read the account's cells and the user key reads the principal.
        // No case in this file posts one — Q484b's own scripts ask only the two
        // forms above — and the arms exist so the match stays exhaustive the
        // way the worker's is.
        AccountQuery::Facts(agent, _code) => {
            AccountAnswer::Facts(nr_block(reach.facts_by_key(job.scope, *agent)))
        }
        AccountQuery::UserKey(first, last) => {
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
/// `scene_name_requests.rs` 578, before its `send`, so a send that fails because
/// the waiter is gone still clears it; and the job was already on the account
/// queue at 440 when the call parked, so the answer that lands has nothing to do
/// with the receiver's liveness. This test is that measurement: it drops the
/// receiver before the worker runs, and the next `llName2Key` through the same
/// door is answered the seeded principal id rather than `NR_ZERO`.
///
/// What is **not** reclaimed is a parked call whose answer never lands at all,
/// which leaves the slot set and later calls answering the zero key with the
/// warning at 419. That needs the region's own worker to abandon a job it had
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
    // the frame's parked `send` at 585 fails on it.
    drop(rx);

    let job = nr_run_worker(&frame, &reach, &mut inbox, "the call whose waiter is gone");
    assert_eq!(
        job.query,
        AccountQuery::ByName("Ade".to_owned(), "Account".to_owned()),
        "5189-5190 was not asked for the split's two words"
    );

    // The slot is free again. The same name through the same door is asked of
    // the reach a second time and answered the recording's account id; a slot
    // that stayed set would answer `NR_ZERO` here and warn at 419 instead.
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
/// 6380-6386), so the frame thread gives the place back on its own request loop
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

// ── The recording, read ──────────────────────────────────────────────────────

/// The recording, the digest over it, the sources behind it and the case table
/// the tool wrote beside it. Four `include_str!` ties: the row's pass names this
/// recording, so a test reads it rather than a reader alone.
const NR_TXT: &str = include_str!("../../../../../fixtures/script-oracle/name-requests.txt");
const NR_SHA: &str = include_str!("../../../../../fixtures/script-oracle/name-requests.sha256");
const NR_LSL: &str = include_str!("../../../../../fixtures/script-oracle/name-requests.lsl");
const NR_CASES: &str =
    include_str!("../../../../../fixtures/script-oracle/name-requests-cases.txt");

fn nr_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// One `script <name> <sha256>` line of the head, in the recording's own order.
fn nr_head_scripts() -> Vec<(&'static str, &'static str)> {
    let mut out = Vec::new();
    for line in NR_TXT.lines() {
        if let Some(rest) = line.strip_prefix("script ") {
            let mut words = rest.split(' ');
            let name = words.next().expect("a script line has no name");
            let hash = words.next().expect("a script line has no hash");
            assert!(words.next().is_none(), "a script line has extra words");
            out.push((name, hash));
        }
    }
    out
}

/// One line of `name-requests-cases.txt`: `name, kind, section, expr, expects`.
/// The tool builds it from the same table the scripts are (`NameRequests.cs`'s
/// `NameRequestsCasesText`), so the two cannot drift, and its `expects` column
/// is the line count `NameCaseLines` gives the case.
#[derive(Clone, Copy)]
struct NrCase {
    name: &'static str,
    kind: &'static str,
    section: &'static str,
    expr: &'static str,
    expects: &'static str,
}

fn nr_cases() -> Vec<NrCase> {
    NR_CASES
        .lines()
        .map(|line| {
            let fields: Vec<&str> = line.split('\t').collect();
            assert_eq!(
                fields.len(),
                5,
                "a cases line does not hold five fields: {line:?}"
            );
            NrCase {
                name: fields[0],
                kind: fields[1],
                section: fields[2],
                expr: fields[3],
                expects: fields[4],
            }
        })
        .collect()
}

/// Each script's source as `name-requests.lsl` carries it: the lines between
/// its `// == <name> ==` marker and the next, rejoined with the trailing
/// newline the engine's own source string ends with. That is the rule
/// `notecard_lsl_sources` states for the set beside it, and the one
/// `NameRequestsLsl`'s `Line`-then-`Append` writer produces here: all twenty-four
/// bodies hash to their recorded lines under it and no other.
fn nr_lsl_sources() -> Vec<(&'static str, String)> {
    let mut out: Vec<(&'static str, String)> = Vec::new();
    let mut tag: Option<&'static str> = None;
    let mut body: Vec<&'static str> = Vec::new();
    for line in NR_LSL.lines() {
        if let Some(name) = line
            .strip_prefix("// == ")
            .and_then(|rest| rest.strip_suffix(" =="))
        {
            if let Some(previous) = tag.replace(name) {
                out.push((previous, body.join("\n") + "\n"));
                body.clear();
            }
            continue;
        }
        if tag.is_some() {
            body.push(line);
        }
    }
    if let Some(name) = tag {
        out.push((name, body.join("\n") + "\n"));
    }
    out
}

/// One parsed section: the prim its scripts ran in, every said line's bytes in
/// order, and the pending-event count it left.
struct NrSection {
    name: &'static str,
    prim: &'static str,
    says: Vec<Vec<u8>>,
    queue: usize,
}

fn nr_sections() -> Vec<NrSection> {
    let mut out: Vec<NrSection> = Vec::new();
    for line in NR_TXT.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("section") => {
                let name = words.next().expect("a section line has no name");
                assert!(words.next().is_none(), "a section line has extra words");
                out.push(NrSection {
                    name,
                    prim: "",
                    says: Vec::new(),
                    queue: 0,
                });
            }
            Some("prim") => {
                let section = out.last_mut().expect("a prim line before any section");
                section.prim = words.next().expect("a prim line has no key");
                assert_eq!(words.next(), Some("at"), "a prim line has no position");
                let numbers: Vec<&str> = words.by_ref().collect();
                assert_eq!(
                    numbers.len(),
                    3,
                    "a prim line's position is not three numbers"
                );
                assert!(words.next().is_none(), "a prim line has extra words");
            }
            Some("said") => {
                let section = out.last_mut().expect("a said line before any section");
                let channel: i32 = words
                    .next()
                    .expect("a said line has no channel")
                    .parse()
                    .expect("the said channel is a number");
                assert_eq!(channel, 0, "the recording holds a say on channel {channel}");
                let hex = words.next().expect("a said line has no hex");
                assert!(
                    hex.len().is_multiple_of(2),
                    "the hex in the recording has a half byte"
                );
                let bytes: Vec<u8> = (0..hex.len() / 2)
                    .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).expect("recording hex"))
                    .collect();
                assert!(words.next().is_none(), "a said line has extra words");
                section.says.push(bytes);
            }
            Some("queue") => {
                let section = out.last_mut().expect("a queue line before any section");
                section.queue = words
                    .next()
                    .expect("a queue line has no count")
                    .parse()
                    .expect("the queue count is a number");
                assert!(words.next().is_none(), "a queue line has extra words");
            }
            Some("engine") | Some("pin") | Some("script") => {
                // The head's three kinds, and each section's own engine line:
                // checked by the tests below rather than folded into a section.
            }
            other => panic!("unknown line in name-requests.txt: {other:?}"),
        }
    }
    out
}

#[test]
fn the_recording_is_the_file_its_digest_names_at_the_pin() {
    assert_eq!(
        nr_sha256(NR_TXT.as_bytes()),
        NR_SHA.trim(),
        "name-requests.txt is not the file its digest records"
    );
    let mut lines = NR_TXT.lines();
    let pin = lines.next().expect("the recording opens with a pin line");
    assert_eq!(
        pin, "pin 7dbaf74dd6d4c520d31875b7e37a31fade29323a",
        "name-requests.txt is not the recording at Pin10"
    );
    assert_eq!(
        lines.next(),
        Some("engine InWorldz.Phlox"),
        "the recording does not open with its engine"
    );
}

#[test]
fn every_recorded_script_hashes_to_its_source_in_the_lsl() {
    let scripts = nr_head_scripts();
    let sources = nr_lsl_sources();
    assert_eq!(
        scripts.len(),
        sources.len(),
        "the recording and name-requests.lsl disagree on how many scripts the run has"
    );
    assert_eq!(
        scripts.len(),
        nr_cases().len(),
        "the recording, the lsl and the case table disagree on the script count"
    );
    for (index, (name, hash)) in scripts.iter().enumerate() {
        let (tag, source) = &sources[index];
        assert_eq!(
            tag, name,
            "the lsl's script order and the recording's diverge at {name}"
        );
        assert_eq!(
            nr_sha256(source.as_bytes()),
            *hash,
            "script {name} hashes differently than its recorded line"
        );
    }
}

/// The case table's cases for one section, in the table's own order.
fn nr_own_cases(cases: &[NrCase], section: &str) -> Vec<NrCase> {
    cases
        .iter()
        .filter(|case| case.section == section)
        .copied()
        .collect()
}

/// The slice of one section's said lines a single case's run made, as
/// `(start, len)`: the count `NameCaseLines` gives the case, taken in case
/// order. The sections the tool runs one script at a time (`RunNameSection`: rez
/// a case, pump it to `Waiting`, clear the transcript, next case) therefore have
/// a transcript that is exactly their cases' slices concatenated, and the last
/// slice ends the section.
fn nr_case_slices(section: &NrSection, own: &[NrCase]) -> Vec<(usize, usize)> {
    let mut slices = Vec::with_capacity(own.len());
    let mut index = 0;
    for case in own {
        let lines = match case.expects {
            "event" => 2,
            "silent" => 1,
            other => panic!("a case expects {other:?}, which is neither event nor silent"),
        };
        assert!(
            index + lines <= section.says.len(),
            "the {} section runs out of said lines at case {}: it holds {} and the table asks for more",
            section.name,
            case.name,
            section.says.len()
        );
        slices.push((index, lines));
        index += lines;
    }
    assert_eq!(
        index,
        section.says.len(),
        "the {} section's cases account for {index} of its {} said lines",
        section.name,
        section.says.len()
    );
    slices
}

/// The sections the tool runs one script at a time, sliced by the case table:
/// every said line of every section but `primwide` is named by the case that
/// said it.
#[test]
fn the_case_table_slices_every_line_of_the_four_single_script_sections() {
    let cases = nr_cases();
    let sections = nr_sections();
    let mut checked = 0;
    for section in &sections {
        if section.name == "primwide" {
            continue;
        }
        let own = nr_own_cases(&cases, section.name);
        assert!(
            !own.is_empty(),
            "the case table holds no case for the {} section",
            section.name
        );
        for (case, (start, lines)) in own.iter().zip(nr_case_slices(section, &own)) {
            for offset in 0..lines {
                let text = String::from_utf8(section.says[start + offset].clone())
                    .expect("a said line is the recording's utf-8");
                assert!(
                    text.starts_with(case.name),
                    "the {} section's line {} is {text:?}, which case {} did not say",
                    section.name,
                    start + offset,
                    case.name
                );
            }
        }
        checked += 1;
    }
    assert_eq!(
        checked,
        sections.len() - 1,
        "every section but primwide is checked by the case table"
    );
}

/// `primwide` is the one section the tool runs with both scripts in the prim
/// before either runs (`RunNamePrimwide`), so its transcript is not the cases'
/// lines concatenated: the asker draws the query, the listener hears the answer
/// the prim carries, and the section is the asker's key line plus one event line
/// per case. Both of its cases expect an event and one of the two is the
/// `request`, which is what makes three the count the table implies.
#[test]
fn the_primwide_section_is_the_two_scripts_sharing_one_prim() {
    let cases = nr_cases();
    let sections = nr_sections();
    let section = sections
        .iter()
        .find(|section| section.name == "primwide")
        .expect("the recording holds no primwide section");
    let own: Vec<NrCase> = cases
        .iter()
        .filter(|case| case.section == "primwide")
        .copied()
        .collect();
    assert_eq!(
        own.len(),
        2,
        "the case table holds {} primwide cases, the section runs two scripts",
        own.len()
    );
    let asker = own
        .iter()
        .find(|case| case.kind == "request")
        .expect("the primwide section holds no asking case");
    assert_eq!(
        asker.expects, "event",
        "the asking case expects no event, so it would carry no event line"
    );
    let expected = 1 + own.len();
    for case in &own {
        assert_eq!(
            case.expects, "event",
            "the {} case expects no event, so the prim would hear nothing from it",
            case.name
        );
        let heard = section
            .says
            .iter()
            .filter(|bytes| {
                String::from_utf8_lossy(bytes).starts_with(&format!("{} ds ", case.name))
            })
            .count();
        assert_eq!(
            heard, 1,
            "the primwide section holds {heard} event lines from {}, not one",
            case.name
        );
    }
    let keys = section
        .says
        .iter()
        .filter(|bytes| String::from_utf8_lossy(bytes).starts_with(&format!("{} key", asker.name)))
        .count();
    assert_eq!(
        keys, 1,
        "the primwide section holds {keys} key lines from {}, not one",
        asker.name
    );
    assert_eq!(
        section.says.len(),
        expected,
        "the primwide section said {} lines, the two shared scripts imply {expected}",
        section.says.len()
    );
    // The listener's event is the pin's synchronous dispatch inside the asker's
    // call, so it is the section's first line. Ferroan owes the key from the call
    // and the event rides the prim's fan-out, and the listener still hears first:
    // the script the call parks for its 100 ms is the asker, and the listener is
    // the one free to run the event it was posted. The whole section, every line
    // in the recording's order, is asserted by
    // `the_primwide_prim_says_the_lines_the_recording_carries` below.
    let first = String::from_utf8_lossy(&section.says[0]).to_string();
    assert!(
        first.starts_with("primwide_listen ds "),
        "the recording's first primwide line is {first:?}, which is not the listener's event"
    );
}

/// The census: which of the recording's sources Ferroan's engine compiles and
/// which it refuses. The refusal is not this row's to close — `docs/found/Q493.md`
/// records that Ferroan's engine refuses `string + key` where the pin's accepts
/// it, that closing it is a patch to the pinned SLua tree under
/// `crates/ferroan-scripting/slua-patch/`, and that it needs a row of its own.
/// What the census fixes is the extent: the `llName2Key` sources say their key by
/// concatenating it onto a string, so those do not compile here and the rest do.
/// A source that stops compiling, or one that starts, reddens this test and the
/// record has to follow.
#[test]
fn the_engine_compiles_every_recorded_source_but_the_key_concatenations() {
    let sources = nr_lsl_sources();
    let mut compiled: Vec<&str> = Vec::new();
    let mut refused: Vec<(&str, String)> = Vec::new();
    for (name, source) in &sources {
        match nr_start_alone(source) {
            RegionScriptOutcome::Refused(text) => refused.push((name, text)),
            _ => compiled.push(*name),
        }
    }
    let concat: Vec<&str> = sources
        .iter()
        .filter(|(_, source)| source.contains("+ llName2Key("))
        .map(|(name, _)| *name)
        .collect();
    let refused_names: Vec<&str> = refused.iter().map(|(name, _)| *name).collect();
    assert_eq!(
        refused_names,
        concat,
        "the engine refused {} and compiled {} of the recording's sources",
        refused_names.len(),
        compiled.len()
    );
    for name in &concat {
        assert!(
            refused_names.contains(name),
            "{name} concatenates a key onto a string and the engine compiled it, so the gap docs/found/Q493.md records is closed and this census is stale"
        );
    }
    for (name, text) in &refused {
        assert!(
            text.contains("Parse Errors"),
            "{name} was refused outside the parse, so it is not the string-plus-key gap: {text}"
        );
    }
}

/// One source through the frame's own start, in a frame of its own: the census
/// is about what the engine compiles, and a session left held would not be.
fn nr_start_alone(source: &str) -> RegionScriptOutcome {
    let reach = Arc::new(RecordingReach::new());
    let frame = nr_scene(&reach);
    let item = RegionScriptItem {
        item_id: Uuid::from_u128(NR_ITEM),
        part_id: Uuid::from_u128(NR_PRIM),
        asset_id: Uuid::nil(),
    };
    let (tx, _rx) = std::sync::mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    frame
        .start_region_script(item, source.as_bytes(), true, sink, shipped_layout())
        .expect("the start posts")
        .blocking_wait()
        .expect("the start answers")
}

// ── The recording, driven ────────────────────────────────────────────────────

/// The region clock the drives start from, as `notecard_replay.rs`'s own `Run`
/// starts its `T0`.
const NR_T0: u64 = 5_000;

/// How far each pump walks the region clock. The pin's pause is a pause on the
/// engine's clock and not on the host's, so a drive that read the wallclock
/// would report the host's speed; a drive that left the clock still would report
/// nothing at all, because the handler the call parked never wakes. The step is
/// the engine's and the wait beside it is the host's.
const NR_STEP_MS: u64 = 20;

/// The agent a case's own expression names, read out of the fixture's column and
/// not written beside the assertion. `None` for the case whose expression is not
/// a key — the parse refusal — and for the `primwide` cases, whose expression
/// column names the section and not a call.
fn nr_case_agent(case: &NrCase) -> Option<u128> {
    let open = case.expr.find('"')? + 1;
    let close = case.expr[open..].find('"')? + open;
    Uuid::parse_str(&case.expr[open..close])
        .ok()
        .map(|key| key.as_u128())
}

/// The two words a case's own expression asks for, split at the first space as
/// the frame's scan splits them. `None` for a one-part name, which 5175 answers
/// with the resident's own last name.
fn nr_case_words(case: &NrCase) -> Option<(String, String)> {
    let open = case.expr.find('"')? + 1;
    let close = case.expr[open..].find('"')? + open;
    nr_split_words(&case.expr[open..close])
}

/// The same split, of text the recording already raised.
fn nr_split_words(text: &str) -> Option<(String, String)> {
    let split = text.find(' ')?;
    Some((text[..split].to_owned(), text[split + 1..].to_owned()))
}

/// The lines one case's run made, sliced out of its section by the case table.
fn nr_case_says(section: &NrSection, cases: &[NrCase], case: &NrCase) -> Vec<String> {
    let own = nr_own_cases(cases, section.name);
    let slices = nr_case_slices(section, &own);
    let position = own
        .iter()
        .position(|own| own.name == case.name)
        .unwrap_or_else(|| panic!("the case table holds no {} case", case.name));
    let (start, lines) = slices[position];
    section.says[start..start + lines]
        .iter()
        .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
        .collect()
}

/// The data of the case's event line, which is the name the pin raised for it.
fn nr_ds_data<'a>(says: &'a [String], case: &NrCase) -> Option<&'a str> {
    let prefix = format!("{} ds ", case.name);
    says.iter().find_map(|line| line.strip_prefix(&prefix))
}

/// One section's scene: the agent the region holds, seated with the words the
/// recording's own lines carry, and the account the reach answers.
///
/// The words are read out of the fixture and not written here — the data of the
/// `ds` line the section's asking case raised, or, for a section whose asking
/// case raised none, the words the section's scan expression asks for — so a
/// seat and the reach cannot drift from the recording they answer.
struct NrScene {
    /// The agent, its two words, and whether the region holds it as a child.
    seat: Option<(u128, String, String, bool)>,
    /// The accounts `GetUserAccount(scopeID, agent)` answers, by principal id.
    keys: Vec<(u128, String, String)>,
}

/// Which sections' agents the region holds in its presence map, and whether as a
/// child. This is `NameRequests.cs`'s seeding and the recording does not carry
/// it: an agent the region holds and one the account answers raise the same two
/// lines. Everything else [`nr_scene_of`] reads out of the fixture.
fn nr_holds(section: &str) -> Option<bool> {
    match section {
        "region" => Some(false),
        "child" => Some(true),
        "nonascii" => Some(false),
        _ => None,
    }
}

fn nr_scene_of(section: &NrSection, cases: &[NrCase]) -> NrScene {
    let held = nr_holds(section.name);
    let own = nr_own_cases(cases, section.name);
    let asking = own
        .iter()
        .find(|case| case.kind == "request")
        .unwrap_or_else(|| panic!("the {} section holds no asking case", section.name));
    let agent = nr_case_agent(asking);
    let raised = nr_case_says(section, cases, asking);
    let words = nr_ds_data(&raised, asking)
        .and_then(nr_split_words)
        .or_else(|| {
            own.iter()
                .find(|case| case.kind == "name2key")
                .and_then(nr_case_words)
        });
    NrScene {
        seat: match (held, agent, &words) {
            (Some(child), Some(agent), Some((first, last))) => {
                Some((agent, first.clone(), last.clone(), child))
            }
            _ => None,
        },
        keys: match (held, agent, &words) {
            (None, Some(agent), Some((first, last))) => vec![(agent, first.clone(), last.clone())],
            _ => Vec::new(),
        },
    }
}

/// The reach [`nr_scene_of`] gives the frame: the accounts the recording's own
/// lines carry, and nothing else, so a key the recording does not name answers
/// the null account.
fn nr_reach_of(scene: &NrScene) -> Arc<RecordingReach> {
    let mut reach = RecordingReach::new();
    for (agent, first, last) in &scene.keys {
        reach = reach.with_key(*agent, first, last);
    }
    Arc::new(reach)
}

/// Every say one or more recorded scripts made, driven through the frame's own
/// start, in arrival order.
///
/// The region's account worker is another crate's
/// (`crates/ferroan-region/src/account_drive.rs`) and this door is the frame's,
/// so the lookup the frame posted is answered here the way the worker answers
/// it, off the inbox the frame handed over, and the event the answer owes rides
/// the prim's fan-out.
fn nr_drive(
    frame: &TerrainFrame,
    reach: &RecordingReach,
    sources: &[&[u8]],
    want: usize,
) -> Vec<String> {
    let thread = frame
        .script_thread_handle()
        .expect("the frame is running")
        .blocking_wait()
        .expect("the handle answers")
        .expect("the frame started a script thread");
    thread
        .set_region_clock(Some(NR_T0))
        .expect("the clock freezes");
    let (tx, rx) = std::sync::mpsc::channel();
    let mut inbox = frame.account_inbox();
    let mut says: Vec<String> = Vec::new();
    let drain = |says: &mut Vec<String>| {
        while let Ok(note) = rx.try_recv() {
            match note {
                RegionNote::Says(s) => {
                    for say in s {
                        says.push(String::from_utf8_lossy(&say.message).into_owned());
                    }
                }
                RegionNote::Ran(_) => {}
                other => panic!("the session handed {other:?}"),
            }
        }
    };
    for (index, source) in sources.iter().enumerate() {
        let sender = tx.clone();
        let sink: RegionSink = Box::new(move |note| {
            let _ = sender.send(note);
        });
        let item = RegionScriptItem {
            item_id: Uuid::from_u128(NR_ITEM + index as u128),
            part_id: Uuid::from_u128(NR_PRIM),
            asset_id: Uuid::nil(),
        };
        let outcome = frame
            .start_region_script(item, source, true, sink, shipped_layout())
            .expect("the start posts")
            .blocking_wait()
            .expect("the start answers");
        assert!(
            matches!(outcome, RegionScriptOutcome::Started { .. }),
            "the recorded script did not start: {outcome:?}"
        );
    }
    let deadline = Instant::now() + NR_WAIT;
    let mut tick = 0u64;
    let mut quiet: Option<Instant> = None;
    loop {
        drain(&mut says);
        if let Some(until) = quiet
            && Instant::now() >= until
        {
            // Nothing more arrives: the case's slice is the whole of what the
            // pin's run said, and a line past it is a line the recording does
            // not carry.
            break;
        }
        if says.len() >= want && quiet.is_none() {
            quiet = Some(Instant::now() + Duration::from_millis(300));
        }
        assert!(
            quiet.is_some() || Instant::now() < deadline,
            "the drive said {} of the {} lines the recording carries: {says:?}",
            says.len(),
            want
        );
        if let Some(inbox) = inbox.as_mut() {
            while let Ok(job) = inbox.try_recv() {
                let answer = match &job.query {
                    AccountQuery::ByKey(agent) => {
                        AccountAnswer::Name(nr_block(reach.name_by_key(job.scope, *agent)))
                    }
                    AccountQuery::ByName(first, last) => {
                        AccountAnswer::Key(nr_block(reach.key_by_name(job.scope, first, last)))
                    }
                    // Q485's two forms, as the worker's match answers them; no
                    // case in this file posts one.
                    AccountQuery::Facts(agent, _code) => {
                        AccountAnswer::Facts(nr_block(reach.facts_by_key(job.scope, *agent)))
                    }
                    AccountQuery::UserKey(first, last) => {
                        AccountAnswer::Key(nr_block(reach.key_by_name(job.scope, first, last)))
                    }
                };
                frame
                    .account_resolved(job, answer)
                    .expect("the frame takes the answer");
            }
        }
        tick += 1;
        let report = thread
            .set_region_clock(Some(NR_T0 + tick * NR_STEP_MS))
            .expect("the pump runs");
        assert!(!report.capped, "the pump hit a cap");
        std::thread::sleep(NR_TICK);
    }
    says
}

/// The sections the tool runs one script at a time, replayed: each case's own
/// script — the recording's source, out of `name-requests.lsl` — driven alone
/// through the frame's start, against the slice of the section the case table
/// gives it, byte for byte and in order.
///
/// The cases whose script concatenates a key onto a string are not driven, and
/// the census test above fixes that set: the engine refuses those sources and
/// `docs/found/Q493.md` records that closing it is a patch to the pinned SLua
/// tree and needs a row of its own. What is driven here is the whole of what
/// this row's door answers — every `llRequestUsername` and
/// `llRequestDisplayName` case the recording carries outside `primwide`.
#[test]
fn the_recorded_requests_say_what_the_recording_says() {
    let cases = nr_cases();
    let sections = nr_sections();
    let sources = nr_lsl_sources();
    let mut driven: Vec<&str> = Vec::new();
    let mut blocked: Vec<&str> = Vec::new();
    for section in &sections {
        if section.name == "primwide" {
            continue;
        }
        let own = nr_own_cases(&cases, section.name);
        let slices = nr_case_slices(section, &own);
        let scene = nr_scene_of(section, &cases);
        let reach = nr_reach_of(&scene);
        for (case, (start, lines)) in own.iter().zip(slices) {
            let source = &sources
                .iter()
                .find(|(name, _)| *name == case.name)
                .unwrap_or_else(|| panic!("the lsl holds no body for {}", case.name))
                .1;
            if source.contains("+ llName2Key(") {
                blocked.push(case.name);
                continue;
            }
            let frame = nr_scene(&reach);
            if let Some((agent, first, last, child)) = &scene.seat {
                nr_seat(&frame, *agent, first, last, *child);
            }
            let got = nr_drive(&frame, &reach, &[source.as_bytes()], lines);
            let want: Vec<String> = section.says[start..start + lines]
                .iter()
                .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
                .collect();
            assert_eq!(
                got, want,
                "the {} section's {} said something else",
                section.name, case.name
            );
            driven.push(case.name);
        }
    }
    assert!(
        !driven.is_empty(),
        "the replay drove nothing: the census refuses every recorded source"
    );
    for name in &driven {
        let case = cases
            .iter()
            .find(|case| case.name == *name)
            .expect("named above");
        assert_eq!(
            case.kind, "request",
            "{name} is not one of the two requests this row's door answers, so the replay is comparing something else"
        );
    }
    for name in &blocked {
        let case = cases
            .iter()
            .find(|case| case.name == *name)
            .expect("named above");
        assert_eq!(
            case.kind, "name2key",
            "{name} is blocked by the engine's parse refusal and is not a scan case, so the census is wider than the gap docs/found/Q493.md records"
        );
    }
}

/// The `primwide` section: both of its scripts in the one prim, driven together
/// in the order the section rez's them, read against the section's three lines —
/// the whole of it, every line and no line, in the order the recording carries.
///
/// The order is the one the found record raised and it is the pin's. The pin
/// raises the `dataserver` event inside the call, so the listener hears the
/// answer before the asker says the key it drew. Ferroan owes the key from the
/// call and the event rides the prim's fan-out, and the listener still hears
/// first: the script the call parks for its 100 ms is the asker, and the
/// listener is the one free to run the event it was posted.
#[test]
fn the_primwide_prim_says_the_lines_the_recording_carries() {
    let cases = nr_cases();
    let sections = nr_sections();
    let sources = nr_lsl_sources();
    let primwide = sections
        .iter()
        .find(|section| section.name == "primwide")
        .expect("the recording holds no primwide section");
    let region = sections
        .iter()
        .find(|section| section.name == "region")
        .expect("the recording holds no region section");
    // The section runs in the region's prim and holds the region's agent. The
    // recording's own prim line is the witness for the prim, and the region
    // section's asking case is the scene, because the case table's `primwide`
    // rows name the section and not a call.
    assert_eq!(
        primwide.prim, region.prim,
        "the primwide section ran in a prim the recording does not name as the region's"
    );
    let scene = nr_scene_of(region, &cases);
    let reach = nr_reach_of(&scene);
    let frame = nr_scene_with(vec![nr_pair_part()], &reach);
    if let Some((agent, first, last, child)) = &scene.seat {
        nr_seat(&frame, *agent, first, last, *child);
    }
    let body = |name: &str| {
        sources
            .iter()
            .find(|(script, _)| *script == name)
            .unwrap_or_else(|| panic!("the lsl holds no body for {name}"))
            .1
            .clone()
    };
    let listener = body("primwide_listen");
    let asker = body("primwide_ask");
    let got = nr_drive(
        &frame,
        &reach,
        &[listener.as_bytes(), asker.as_bytes()],
        primwide.says.len(),
    );
    let want: Vec<String> = primwide
        .says
        .iter()
        .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
        .collect();
    let mut got_sorted = got.clone();
    let mut want_sorted = want.clone();
    got_sorted.sort();
    want_sorted.sort();
    assert_eq!(
        got_sorted, want_sorted,
        "the primwide prim said lines the recording does not carry, or missed ones it does"
    );
    assert_eq!(
        got, want,
        "the primwide prim said the recording's lines in another order"
    );
}
