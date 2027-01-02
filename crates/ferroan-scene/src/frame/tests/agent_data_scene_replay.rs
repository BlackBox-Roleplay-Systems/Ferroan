// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q485's two requests through the scene door a production call takes, the
//! recording driven line for line, and the three bounds the open set answers.
//!
//! `fixtures/script-oracle/agent-data.txt` is the pin's recording of
//! `llRequestAgentData` and `llRequestUserKey` at `7dbaf74dd6` — six sections,
//! 36 scripts and 68 said lines — and this file replays it: each recorded
//! script's own source, out of `agent-data.lsl`, driven through the frame's
//! start and read against the slice of its section the case table gives it, line
//! for line and in order. `primwide`, the one section the tool runs with both of
//! its scripts in the prim, is compared in the pin's own order. The rig section
//! carries no said line: its six `sleep` and three `cache` lines are the times
//! no say can carry, and the rig test below re-measures the sleeps through the
//! door and pins the cache constants the recording read by reflection.
//!
//! # The privacy subset
//!
//! The `privacy` section records the pin's six `DATA_ONLINE` answers over
//! remote keys, and three of them are `1` — the owner's own key, a friend of
//! the owner online elsewhere, and a stranger whose status is not hidden
//! (`LSLSystemAPI.cs` 5007, 5011-5012 and 5021-5022 at Pin10). Ferroan tells
//! online status for a local root agent and `0` for every remote key — a strict
//! subset of the pin's six, never more (`docs/found/Q485.md` carries the
//! branches). The replay therefore does not compare those three lines as
//! recorded: it asserts Ferroan's `0` against them and pins the divergence set
//! as a constant of this file, so a Ferroan that ever told more than the pin
//! fails the replay and the brief's defect direction has a witness.
//!
//! # The three bounds
//!
//! The open set is bounded per script by [`OPEN_AGENT_REQUESTS_PER_SCRIPT`], and
//! the route it rides is Q484b's: [`NAME_REQUEST_PLACES`] places and
//! [`NAME_REQUEST_WAITING`] waiters on the region queue. The cap test witnesses
//! the arithmetic from the side it can be witnessed from — 17 asks from one
//! script leave the six places held, the waiters full at
//! `OPEN_AGENT_REQUESTS_PER_SCRIPT - NAME_REQUEST_PLACES`, the per-script
//! refusal on `script.open-agent-requests` for the 17th, and the queue's two
//! region bounds untouched — and that answering one job lets the next waiter's
//! job through. The reset-drop test witnesses the open set's other half: a
//! `Request::ListenRelease` — the reset and state change, the pin's
//! `ReleaseScriptResources` clearing `m_PendingDataserver` at 813 — drops the
//! script's open queries, and an answer that lands for one afterwards finds its
//! asker skipped by the fan-out while the script hears only the key it was
//! already owed.
//!
//! The cache test is the tripwire the recording's three `cache` lines ask for:
//! Ferroan caches neither lookup, so two identical calls leave two jobs with two
//! distinct queries, and a cache Ferroan ever adds has to answer for the pin's
//! times or redden here.
//!
//! No census is needed where Q484b's needed one: none of the 36 recorded
//! sources concatenates a key onto a string, so the engine compiles every one of
//! them and the drives below are the whole of the compile witness.

use super::notecard_replay::{notecard_config, notecard_frame, script_row};
use super::*;
use crate::name_requests::{
    AccountAnswer, AccountFacts, AccountFuture, AccountJob, AccountNames, AccountQuery,
    NAME_REQUEST_PLACES, NAME_REQUEST_WAITING, OPEN_AGENT_REQUESTS_PER_SCRIPT,
};
use ferroan_scripting::{RegionNote, SceneArgs, SessionId};
use std::sync::{Mutex, mpsc::Sender};
use std::time::{Duration, Instant};

/// The longest the replay waits for the frame's answer to a scene call or for a
/// job on the account queue. The frame is a loop like every other replay's in
/// this folder and nothing here drives a script but the drive tests, so the wait
/// is for the loop and the engine's quanta.
const AD_WAIT: Duration = Duration::from_secs(30);

/// The polling interval while a job is waited for on the test's own thread.
const AD_TICK: Duration = Duration::from_millis(5);

/// The ids `tools/script-oracle/Sets/AgentData.cs` pins at 141-158: the root
/// resident, the script's own prim, the stranger in no scene, the two seeded
/// accounts' principal ids, the child, and the three privacy keys. The owner is
/// the one every harness shares (`Program.cs`'s `Owner`, 33); the item is this
/// fixture's own, because the oracle's harness rezzes on an item and asset pair
/// it never records and no leg here reads it but the fan-out's asker.
const AD_OWNER: u128 = 0x0000_0000_0000_0000_0000_0000_0000_2222;
const AD_RESIDENT: u128 = 0x0000_0000_0000_0000_0000_0000_4850_0011;
const AD_PRIM: u128 = 0x0000_0000_0000_0000_0000_0000_4850_0012;
const AD_STRANGER: u128 = 0x0000_0000_0000_0000_0000_0000_4850_0013;
const AD_ACCOUNT: u128 = 0x0000_0000_0000_0000_0000_0000_4850_0014;
const AD_CHILD: u128 = 0x0000_0000_0000_0000_0000_0000_4850_0015;
const AD_LANE: u128 = 0x0000_0000_0000_0000_0000_0000_4850_0016;
const AD_FRIEND: u128 = 0x0000_0000_0000_0000_0000_0000_4850_0017;
const AD_OFFLINE: u128 = 0x0000_0000_0000_0000_0000_0000_4850_0018;
const AD_OFFER: u128 = 0x0000_0000_0000_0000_0000_0000_4850_0019;
const AD_ITEM: u128 = 0x0000_0000_0000_0000_0000_0000_4851_0001;

/// The words the same file pins at 160-167, and the prim's own name at 169.
const AD_RESIDENT_FIRST: &str = "Nora";
const AD_RESIDENT_LAST: &str = "Present";
const AD_CHILD_FIRST: &str = "Cal";
const AD_CHILD_LAST: &str = "Child";
const AD_ACCOUNT_FIRST: &str = "Ade";
const AD_ACCOUNT_LAST: &str = "Account";
const AD_LANE_FIRST: &str = "Lane";
const AD_LANE_LAST: &str = "Resident";
const AD_PRIM_NAME: &str = "AgentDataPrim";

/// The seeded account's cells, `AgentData.cs` 176-178: `Created` 1000000000,
/// which `BornOf` (4937-4942) renders `2001-09-09`; `UserTitle` `Manager`, which
/// `AccountTypeOf` (4945-4946) answers; and `UserFlags` `0b1100`, whose two
/// payment bits `PayInfo` (5031-5035) shifts and masks to `3`. The lane
/// account's cells (183-185) are the empty ones the bare-name case needs, and
/// carry no facts leg — only its principal id, by name.
const AD_ACCOUNT_CREATED: i32 = 1_000_000_000;
const AD_ACCOUNT_TITLE: &str = "Manager";
const AD_ACCOUNT_FLAGS: i32 = 0b1100;

/// The pause the pin's bodies leave on every request that draws a query:
/// `llRequestAgentData`'s 16832 and `llRequestUserKey`'s 21052 delay.
const AD_SLEEP_MS: u32 = 100;

/// The privacy cases the recording raised `1` for and Ferroan answers `0` — the
/// divergence the module doc gives, pinned so a Ferroan that ever told more than
/// the pin fails the replay. The order is the case table's.
const AD_DIVERGENT_ONLINE: [&str; 3] = [
    "online_owner_remote_hidden",
    "online_friend_remote_hidden",
    "online_stranger_remote_clear",
];

// ── The reach ────────────────────────────────────────────────────────────────

/// The pin's `World.UserAccountService` for the lookups Q485's two requests
/// post — `GetUserAccount(scopeID, agent)`'s cells at 16799-16800 for the
/// account-backed data codes and `GetUserAccount(scopeID, firstName, lastName)`
/// at 21032 for the user key, both at Pin10 `7dbaf74dd6`. The answer comes from
/// the table the test gives it, and a pair the table does not carry answers
/// `None` — the null account, which is the pin's own answer for a missing
/// service, an account the service does not hold and a lookup that failed
/// (`UserAccountServicesConnector.cs` 382-398).
///
/// The table is why the answers below are the recording's and not a literal
/// written beside the assertion: [`ad_drive`] takes the job the frame posted,
/// asks this reach the query the job carries and posts back what the reach
/// answers, so the principal id and the cells a case asserts are the ones the
/// oracle's lines carry.
struct AgentDataReach {
    by_name: Vec<(String, String, Option<Uuid>)>,
    by_facts: Vec<(u128, AccountFacts)>,
}

impl AgentDataReach {
    fn new() -> Self {
        Self {
            by_name: Vec::new(),
            by_facts: Vec::new(),
        }
    }

    /// One account `GetUserAccount(scopeID, first, last)` answers, by the two
    /// words exactly as the frame split them — the user key's lookup.
    fn with_name(mut self, first: &str, last: &str, key: Option<u128>) -> Self {
        self.by_name
            .push((first.to_owned(), last.to_owned(), key.map(Uuid::from_u128)));
        self
    }

    /// One account `GetUserAccount(scopeID, agent)` answers with its cells, for
    /// the account-backed data codes: the same call `with_name` answers with a
    /// principal id, carrying every field the four account codes read.
    fn with_facts(mut self, agent: u128, facts: AccountFacts) -> Self {
        self.by_facts.push((agent, facts));
        self
    }
}

impl AccountNames for AgentDataReach {
    /// `GetUserAccount(scopeID, agent)`'s words, Q484b's `llRequestUsername`
    /// shape. Neither of Q485's two requests posts a `ByKey` query — the data
    /// codes post [`AccountQuery::Facts`] and the user key posts
    /// [`AccountQuery::UserKey`] — so this answers the null account for any key,
    /// which is the answer the pin's connector gives for an account the service
    /// does not hold.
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

    /// `GetUserAccount(scopeID, agent)`'s cells (16799-16800): the null account
    /// for a key its table does not carry, the same answer the row above gives
    /// for what it does not hold.
    fn facts_by_key(&self, _scope: Uuid, agent: Uuid) -> AccountFuture<'_, Option<AccountFacts>> {
        let agent = agent.as_u128();
        let answer = self
            .by_facts
            .iter()
            .find(|(key, _)| *key == agent)
            .map(|(_, facts)| facts.clone());
        Box::pin(async move { answer })
    }
}

/// The account section's reach: the two seeded accounts, the first with the
/// cells its born, type and pay-info answers read and both with the principal
/// ids their user-key answers carry. `AgentData.cs` seeds both at 483-507 and
/// reads them back out of the scene's own service before anything is recorded
/// against them.
fn ad_account_reach() -> Arc<AgentDataReach> {
    Arc::new(
        AgentDataReach::new()
            .with_facts(
                AD_ACCOUNT,
                AccountFacts {
                    first: AD_ACCOUNT_FIRST.to_owned(),
                    last: AD_ACCOUNT_LAST.to_owned(),
                    created: AD_ACCOUNT_CREATED,
                    title: Some(AD_ACCOUNT_TITLE.to_owned()),
                    flags: AD_ACCOUNT_FLAGS,
                },
            )
            .with_name(AD_ACCOUNT_FIRST, AD_ACCOUNT_LAST, Some(AD_ACCOUNT))
            .with_name(AD_LANE_FIRST, AD_LANE_LAST, Some(AD_LANE)),
    )
}

/// The reach a section's scene answers with. Only the `account` section reaches
/// the service — its five account-leg cases and five user-key cases — and the
/// other sections' account-leg cases ask for keys the reach does not carry, so
/// the null account's answers are what they record either way.
fn ad_reach_for(section: &str) -> Arc<AgentDataReach> {
    if section == "account" {
        ad_account_reach()
    } else {
        Arc::new(AgentDataReach::new())
    }
}

// ── The rig ──────────────────────────────────────────────────────────────────

/// The asker's prim: one part carrying the one script item, with the uuid and
/// the name the oracle's own scene gives it. `link_num` is set because the
/// fan-out's prim is the part's local id and the store keys it by link.
fn ad_part() -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(AD_PRIM);
    part.link_num = 1;
    part.name = AD_PRIM_NAME.to_owned();
    part.owner_id = Uuid::from_u128(AD_OWNER);
    part.items.push(script_row(AD_ITEM, "agent-data"));
    part
}

/// A frame holding that prim, with the reach installed and **the account inbox
/// left where it is**. The frame holds the queue's receiver, so an inbox this
/// test never takes leaves the queue open and undrained: that is the state the
/// cap arithmetic below is about.
fn ad_scene(reach: &Arc<AgentDataReach>) -> TerrainFrame {
    ad_scene_with(vec![ad_part()], reach)
}

/// The same frame over other prims: the `primwide` section's prim carries both
/// of its scripts, and the drive starts them in the order the section rez's
/// them.
fn ad_scene_with(parts: Vec<ObjectPart>, reach: &Arc<AgentDataReach>) -> TerrainFrame {
    let frame = notecard_frame(notecard_config(""), parts);
    let names: Arc<dyn AccountNames> = {
        let concrete: Arc<AgentDataReach> = Arc::clone(reach);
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
fn ad_pair_part() -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(AD_PRIM);
    part.link_num = 1;
    part.name = AD_PRIM_NAME.to_owned();
    part.owner_id = Uuid::from_u128(AD_OWNER);
    part.items.push(script_row(AD_ITEM, "primwide_listen"));
    part.items.push(script_row(AD_ITEM + 1, "primwide_ask"));
    part
}

/// One resident in the frame's presence map, root or child, from the pinned key
/// and the pinned two words. This is the rig `name_requests_scene_replay.rs`
/// runs: the attach with the look whose two words are the presence's `Name`,
/// `ScenePresence.cs` 1200-1202 formatting first and last, the login, and then
/// the flag the pin's rig stages either way.
///
/// Both marks come from the same place. `SceneHelpers.AddScenePresence` says of
/// its last stage what it is for — "Stage 3: Complete the entrance into the
/// region. This converts the child agent into a root agent"
/// (`SceneHelpers.cs` 546-560) — and the login pose alone is the earlier stage:
/// the constructor sets `IsChildAgent` at `ScenePresence.cs` 1185 and nothing
/// clears it until `MakeRootAgent` does at 1484. So `post_login` leaves a child,
/// and this rig clears the flag for the root cases exactly as it sets it for the
/// child ones (`SceneHelpers.AddChildScenePresence`, 591-598).
///
/// The mark is read back here, before any call, because a case below cannot get
/// it from the answer: a mark staged and never applied by the inbound drain
/// would leave every case reading the other one's flag and green.
fn ad_seat(frame: &TerrainFrame, agent: u128, first: &str, last: &str, child: bool) {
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

/// The seat a section's scene stages: the agent the region holds, its two words
/// and whether as a child. `region` and `child` hold one apiece and `primwide`
/// runs in the region's prim holding the region's agent; `account` and `privacy`
/// hold none, which is the whole of what their sections record — every account
/// leg answers off the reach and every privacy leg answers `0` for a key the
/// region does not hold.
fn ad_seat_for(section: &str) -> Option<(u128, String, String, bool)> {
    match section {
        "region" | "primwide" => Some((
            AD_RESIDENT,
            AD_RESIDENT_FIRST.to_owned(),
            AD_RESIDENT_LAST.to_owned(),
            false,
        )),
        "child" => Some((
            AD_CHILD,
            AD_CHILD_FIRST.to_owned(),
            AD_CHILD_LAST.to_owned(),
            true,
        )),
        _ => None,
    }
}

/// One scene call on the frame's request channel and the answer the frame's
/// loop gave — the shape the bridge posts, with the agent-data binding's own
/// argument layout: `texts[0]` the key or the name and `ints[0]` the data code
/// (`request_agent_data.cpp`'s `scene_key(L, 1, …)` then
/// `args.ints[0] = pure_int(L, 2)`), or for the user key the bare name in
/// `texts[0]`. The asker is the prim's one script item, so the fan-out's asker
/// and the job's part are both the frame's own and a case can assert either.
fn ad_call(frame: &TerrainFrame, func: i32, texts: Vec<Vec<u8>>, ints: Vec<i32>) -> SceneAnswer {
    let (tx, rx) = std::sync::mpsc::channel();
    ad_post(frame, func, texts, ints, tx);
    rx.recv_timeout(AD_WAIT).expect("the frame did not answer")
}

fn ad_post(
    frame: &TerrainFrame,
    func: i32,
    texts: Vec<Vec<u8>>,
    ints: Vec<i32>,
    reply: Sender<SceneAnswer>,
) {
    frame
        .request(Request::ScriptScene {
            call: SceneCall {
                func,
                session: SessionId::Item(Uuid::nil()),
                owner: SceneOwner::Part(Uuid::from_u128(AD_PRIM)),
                item: Some(Uuid::from_u128(AD_ITEM)),
                args: SceneArgs {
                    texts,
                    ints,
                    ..SceneArgs::default()
                },
            },
            reply,
        })
        .expect("the frame is running");
}

/// The key text the frame's own door gives a call, as the pin's `UUID.TryParse`
/// at 16770 reads it: the hyphenated 36 characters `omv_uuid_parsed` accepts.
fn ad_key_text(agent: u128) -> Vec<u8> {
    Uuid::from_u128(agent).to_string().into_bytes()
}

/// The frame's answer to a request that owes its key: the pin's pause and a
/// query key that is not the zero key. Every leg of the request carries this
/// shape, so a case that asserts it and nothing else is asserting that the key
/// went back — which is the whole of what the pin owes before it looks anything
/// up — and the case's own leg is what the job count beside it says. The sleep
/// is a parameter because the user key's here-scan answer owes none of it
/// (21052): a name the region holds comes back awake.
fn ad_assert_owed_key(answer: SceneAnswer, what: &str, sleep_ms: u32) {
    match answer {
        SceneAnswer::ValueDelayed {
            value: SceneValue::Key(key),
            sleep_ms: got,
            shout: None,
        } => {
            assert_eq!(
                got, sleep_ms,
                "the {what} answer did not carry the rig's {sleep_ms} ms"
            );
            let text = String::from_utf8_lossy(&key);
            let parsed = Uuid::parse_str(&text)
                .unwrap_or_else(|error| panic!("the {what} answer's key is not a key: {error}"));
            assert_ne!(
                parsed,
                Uuid::nil(),
                "the {what} answer drew no query: the parse refusal at 16770 is the \
                 only arm that answers the zero key, and this case parses"
            );
        }
        other => panic!("the {what} answer is not the owed key: {other:?}"),
    }
}

/// The next job off the inbox, waiting for the frame's loop to reach the call
/// that posted it. [`AccountInbox::try_recv`] exists for exactly this: the
/// region's worker awaits `recv`, and a replay on the test's own thread must
/// have an empty queue answer rather than block it.
fn ad_job(inbox: &mut crate::name_requests::AccountInbox, what: &str) -> AccountJob {
    let deadline = Instant::now() + AD_WAIT;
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
                std::thread::sleep(AD_TICK);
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
fn ad_block<F: std::future::Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("the test builds a runtime to run the reach's future")
        .block_on(future)
}

/// This limit's refuse counter out of `ferroan_diag::metrics()`. The counter
/// increments on every hit, including the ones the rate limit suppresses the
/// line for, so it is the witness that does not depend on this test being the
/// first to report the id in the process; the tests below read it as a delta for
/// the same reason.
fn ad_limit_hits(limit: &str) -> u64 {
    let prefix = format!("ferroan_limit_hits_total{{limit=\"{limit}\",action=\"refuse\"}} ");
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
        .unwrap_or(0)
}

/// The per-script bound's counter is process-wide, and libtest runs this
/// binary's tests in parallel, so any test that drives a refusal on it or
/// reads it as a delta takes this guard — a reader would otherwise read
/// inside a driver's window: the cap test's seventeenth ask raises the bound
/// while the cache tripwire asserts it unmoved. The bound reports from the
/// agent-data route alone, and the cap test is the only one that asks one
/// script past the cap.
static SCRIPT_OPEN_GUARD: Mutex<()> = Mutex::new(());

// ── The recording, read ──────────────────────────────────────────────────────

/// The recording, the digest over it, the sources behind it and the case table
/// the tool wrote beside it. Four `include_str!` ties: the row's pass names this
/// recording, so a test reads it rather than a reader alone.
const AD_TXT: &str = include_str!("../../../../../fixtures/script-oracle/agent-data.txt");
const AD_SHA: &str = include_str!("../../../../../fixtures/script-oracle/agent-data.sha256");
const AD_LSL: &str = include_str!("../../../../../fixtures/script-oracle/agent-data.lsl");
const AD_CASES: &str = include_str!("../../../../../fixtures/script-oracle/agent-data-cases.txt");

fn ad_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// One `script <name> <sha256>` line of the head, in the recording's own order.
fn ad_head_scripts() -> Vec<(&'static str, &'static str)> {
    let mut out = Vec::new();
    for line in AD_TXT.lines() {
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

/// One line of `agent-data-cases.txt`: `name, kind, section, expr, expects`.
/// The tool builds it from the same table the scripts are (`AgentData.cs`'s
/// case text), so the two cannot drift, and its `expects` column is the line
/// count the case's run gives: `event` for the 34 cases that raise a key and an
/// answer, `silent` for `userkey_empty`, which draws no query and says its key
/// line and nothing else.
#[derive(Clone, Copy)]
struct AdCase {
    name: &'static str,
    kind: &'static str,
    section: &'static str,
    expr: &'static str,
    expects: &'static str,
}

fn ad_cases() -> Vec<AdCase> {
    AD_CASES
        .lines()
        .map(|line| {
            let fields: Vec<&str> = line.split('\t').collect();
            assert_eq!(
                fields.len(),
                5,
                "a cases line does not hold five fields: {line:?}"
            );
            AdCase {
                name: fields[0],
                kind: fields[1],
                section: fields[2],
                expr: fields[3],
                expects: fields[4],
            }
        })
        .collect()
}

/// Each script's source as `agent-data.lsl` carries it: the lines between its
/// `// == <name> ==` marker and the next, rejoined with the trailing newline the
/// engine's own source string ends with. That is the rule `notecard_lsl_sources`
/// states for the set beside it, and the one `AgentDataLsl`'s writer produces
/// here: all 36 bodies hash to their recorded lines under it and no other.
fn ad_lsl_sources() -> Vec<(&'static str, String)> {
    let mut out: Vec<(&'static str, String)> = Vec::new();
    let mut tag: Option<&'static str> = None;
    let mut body: Vec<&'static str> = Vec::new();
    for line in AD_LSL.lines() {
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
/// order, the pending-event count it left, and — for the `rig` section, which
/// carries no prim and no said lines — the `sleep` and `cache` readings the
/// harness measured and read by reflection.
struct AdSection {
    name: &'static str,
    prim: &'static str,
    says: Vec<Vec<u8>>,
    queue: usize,
    sleeps: Vec<(String, u32)>,
    cache: Vec<(String, i64)>,
}

fn ad_sections() -> Vec<AdSection> {
    let mut out: Vec<AdSection> = Vec::new();
    for line in AD_TXT.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("section") => {
                let name = words.next().expect("a section line has no name");
                assert!(words.next().is_none(), "a section line has extra words");
                out.push(AdSection {
                    name,
                    prim: "",
                    says: Vec::new(),
                    queue: 0,
                    sleeps: Vec::new(),
                    cache: Vec::new(),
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
            Some("sleep") => {
                let section = out.last_mut().expect("a sleep line before any section");
                let case = words.next().expect("a sleep line has no case");
                let ms: u32 = words
                    .next()
                    .expect("a sleep line has no milliseconds")
                    .parse()
                    .expect("the sleep is a number");
                assert!(words.next().is_none(), "a sleep line has extra words");
                section.sleeps.push((case.to_owned(), ms));
            }
            Some("cache") => {
                let section = out.last_mut().expect("a cache line before any section");
                let constant = words.next().expect("a cache line has no constant");
                let value: i64 = words
                    .next()
                    .expect("a cache line has no value")
                    .parse()
                    .expect("the cache value is a number");
                assert!(words.next().is_none(), "a cache line has extra words");
                section.cache.push((constant.to_owned(), value));
            }
            Some("engine") | Some("pin") | Some("script") => {
                // The head's three kinds, and each section's own engine line:
                // checked by the tests below rather than folded into a section.
            }
            other => panic!("unknown line in agent-data.txt: {other:?}"),
        }
    }
    out
}

#[test]
fn the_recording_is_the_file_its_digest_names_at_the_pin() {
    assert_eq!(
        ad_sha256(AD_TXT.as_bytes()),
        AD_SHA.trim(),
        "agent-data.txt is not the file its digest records"
    );
    let mut lines = AD_TXT.lines();
    let pin = lines.next().expect("the recording opens with a pin line");
    assert_eq!(
        pin, "pin 7dbaf74dd6d4c520d31875b7e37a31fade29323a",
        "agent-data.txt is not the recording at Pin10"
    );
    assert_eq!(
        lines.next(),
        Some("engine InWorldz.Phlox"),
        "the recording does not open with its engine"
    );
}

#[test]
fn every_recorded_script_hashes_to_its_source_in_the_lsl() {
    let scripts = ad_head_scripts();
    let sources = ad_lsl_sources();
    let cases = ad_cases();
    assert_eq!(
        scripts.len(),
        sources.len(),
        "the recording and agent-data.lsl disagree on how many scripts the run has"
    );
    // The 35 case scripts and the rig's one idle script, which is not a case and
    // carries no line: 36 in the head, 36 in the lsl, 35 in the table plus one.
    assert_eq!(
        scripts.len(),
        cases.len() + 1,
        "the recording, the lsl and the case table disagree on the script count"
    );
    assert_eq!(
        sources.last().expect("the lsl holds a script").0,
        "idle",
        "the rig's idle script is the lsl's last body, not a case script"
    );
    for (index, (name, hash)) in scripts.iter().enumerate() {
        let (tag, source) = &sources[index];
        assert_eq!(
            tag, name,
            "the lsl's script order and the recording's diverge at {name}"
        );
        assert_eq!(
            ad_sha256(source.as_bytes()),
            *hash,
            "script {name} hashes differently than its recorded line"
        );
    }
}

/// The case table's cases for one section, in the table's own order.
fn ad_own_cases(cases: &[AdCase], section: &str) -> Vec<AdCase> {
    cases
        .iter()
        .filter(|case| case.section == section)
        .copied()
        .collect()
}

/// The slice of one section's said lines a single case's run made, as
/// `(start, len)`: the count the case's `expects` gives, taken in case order.
/// The sections the tool runs one script at a time therefore have a transcript
/// that is exactly their cases' slices concatenated, and the last slice ends the
/// section.
fn ad_case_slices(section: &AdSection, own: &[AdCase]) -> Vec<(usize, usize)> {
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
/// every said line of every section but `primwide` and `rig` is named by the
/// case that said it. `rig` carries no said line at all — its readings are the
/// `sleep` and `cache` lines, which the rig test below reads.
#[test]
fn the_case_table_slices_every_line_of_the_four_single_script_sections() {
    let cases = ad_cases();
    let sections = ad_sections();
    let mut checked = 0;
    for section in &sections {
        if section.name == "primwide" || section.name == "rig" {
            continue;
        }
        let own = ad_own_cases(&cases, section.name);
        assert!(
            !own.is_empty(),
            "the case table holds no case for the {} section",
            section.name
        );
        for (case, (start, lines)) in own.iter().zip(ad_case_slices(section, &own)) {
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
        sections.len() - 2,
        "every section but primwide and rig is checked by the case table"
    );
}

/// `primwide` is the one section the tool runs with both scripts in the prim
/// before either runs, so its transcript is not the cases' lines concatenated:
/// the asker draws the query, the listener hears the answer the prim carries,
/// and the section is the listener's event line, the asker's key line and the
/// asker's event line. Both of its cases expect an event and one of the two is
/// the asker, which is what makes three the count the table implies.
#[test]
fn the_primwide_section_is_the_two_scripts_sharing_one_prim() {
    let cases = ad_cases();
    let sections = ad_sections();
    let section = sections
        .iter()
        .find(|section| section.name == "primwide")
        .expect("the recording holds no primwide section");
    let own: Vec<AdCase> = cases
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
        .find(|case| case.kind == "agentdata")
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
    // The listener's event is the first line: the fan-out posts to the prim
    // immediately and the asker is the script that slept 100 ms before its own
    // `llSay`. The whole section, every line in the recording's order, is
    // asserted by `the_primwide_prim_says_the_lines_the_recording_carries` below.
    let first = String::from_utf8_lossy(&section.says[0]).to_string();
    assert!(
        first.starts_with("primwide_listen ds "),
        "the recording's first primwide line is {first:?}, which is not the listener's event"
    );
}

/// The `rig` section's readings: the six sleeps the harness measured with the
/// engine clock frozen, and the three cache constants it read by reflection.
/// These are the pin's times, pinned from `AgentData.cs` 779-790 (the six calls
/// and their expected sleeps, asserted before the rig records them) and
/// `UserAccountCache.cs` 37-39 (the three expiration constants); a regenerated
/// recording that moved either reddens here rather than drifting.
#[test]
fn the_rig_section_carries_the_sleeps_and_cache_constants_the_pin_measured() {
    let sections = ad_sections();
    let rig = sections
        .iter()
        .find(|section| section.name == "rig")
        .expect("the recording holds no rig section");
    assert!(
        rig.says.is_empty(),
        "the rig section carries {} said lines, but it measures sleeps and not says",
        rig.says.len()
    );
    let sleeps: Vec<(&str, u32)> = rig
        .sleeps
        .iter()
        .map(|(name, ms)| (name.as_str(), *ms))
        .collect();
    assert_eq!(
        sleeps,
        vec![
            ("userkey_absent", 100),
            ("userkey_here", 0),
            ("userkey_empty", 0),
            ("agentdata_absent", 100),
            ("agentdata_malformed", 100),
            ("agentdata_local", 100),
        ],
        "the rig's sleeps are not the six the pin measured: a request that goes \
         to the lookup sleeps 100 ms (16832, 21052's delay) and the empty name \
         and the here-scanned name sleep none (21011, 21052)"
    );
    let cache: Vec<(&str, i64)> = rig
        .cache
        .iter()
        .map(|(name, value)| (name.as_str(), *value))
        .collect();
    assert_eq!(
        cache,
        vec![
            ("CACHE_ALIEN_EXPIRATION_SECONDS", 172800),
            ("CACHE_EXPIRATION_SECONDS", 3600),
            ("CACHE_NULL_EXPIRATION_SECONDS", 600),
        ],
        "the rig's cache constants are not the three the pin's UserAccountCache \
         carries at 37-39"
    );
}

// ── The recording, driven ────────────────────────────────────────────────────

/// The region clock the drives start from, as `notecard_replay.rs`'s own `Run`
/// starts its `T0`.
const AD_T0: u64 = 5_000;

/// How far each pump walks the region clock. The pin's pause is a pause on the
/// engine's clock and not on the host's, so a drive that read the wallclock
/// would report the host's speed; a drive that left the clock still would report
/// nothing at all, because the handler the call parked never wakes. The step is
/// the engine's and the wait beside it is the host's.
const AD_STEP_MS: u64 = 20;

/// The lines one case's run made, sliced out of its section by the case table.
fn ad_case_says(section: &AdSection, cases: &[AdCase], case: &AdCase) -> Vec<String> {
    let own = ad_own_cases(cases, section.name);
    let slices = ad_case_slices(section, &own);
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

/// The data of the case's event line, which is the answer the pin raised for it.
fn ad_ds_data<'a>(says: &'a [String], case: &AdCase) -> Option<&'a str> {
    let prefix = format!("{} ds ", case.name);
    says.iter().find_map(|line| line.strip_prefix(&prefix))
}

/// The remote key a `privacy` case asks about, pinned from `AgentData.cs`
/// 141-158: the tool-wide owner, the friend the owner has online elsewhere, the
/// stranger whose status the case hides or does not, the offer the other side
/// has not answered, and the friend who is offline. Every one is a key the
/// privacy scene holds no presence for, which is what makes Ferroan's `0` for
/// all six the pin's strict subset and not a different question.
fn ad_privacy_key(name: &str) -> u128 {
    match name {
        "online_owner_remote_hidden" => AD_OWNER,
        "online_friend_remote_hidden" => AD_FRIEND,
        "online_stranger_remote_clear" | "online_stranger_remote_hidden" => AD_STRANGER,
        "online_offer_unanswered_remote_hidden" => AD_OFFER,
        "online_friend_offline" => AD_OFFLINE,
        other => panic!("the case table holds no privacy case named {other:?}"),
    }
}

/// Every say one or more recorded scripts made, driven through the frame's own
/// start, in arrival order.
///
/// The region's account worker is another crate's
/// (`crates/ferroan-region/src/account_drive.rs`) and this door is the frame's,
/// so the lookup the frame posted is answered here the way the worker answers
/// it, off the inbox the frame handed over, and the event the answer owes rides
/// the prim's fan-out.
fn ad_drive(
    frame: &TerrainFrame,
    reach: &AgentDataReach,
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
        .set_region_clock(Some(AD_T0))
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
            item_id: Uuid::from_u128(AD_ITEM + index as u128),
            part_id: Uuid::from_u128(AD_PRIM),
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
    let deadline = Instant::now() + AD_WAIT;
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
                        AccountAnswer::Name(ad_block(reach.name_by_key(job.scope, *agent)))
                    }
                    AccountQuery::ByName(first, last) => {
                        AccountAnswer::Key(ad_block(reach.key_by_name(job.scope, first, last)))
                    }
                    AccountQuery::Facts(agent, _code) => {
                        AccountAnswer::Facts(ad_block(reach.facts_by_key(job.scope, *agent)))
                    }
                    AccountQuery::UserKey(first, last) => {
                        AccountAnswer::Key(ad_block(reach.key_by_name(job.scope, first, last)))
                    }
                };
                frame
                    .account_resolved(job, answer)
                    .expect("the frame takes the answer");
            }
        }
        tick += 1;
        let report = thread
            .set_region_clock(Some(AD_T0 + tick * AD_STEP_MS))
            .expect("the pump runs");
        assert!(!report.capped, "the pump hit a cap");
        std::thread::sleep(AD_TICK);
    }
    says
}

/// The four single-script sections replayed: each case's own script — the
/// recording's source, out of `agent-data.lsl` — driven alone through the
/// frame's start, against the slice of the section the case table gives it, byte
/// for byte and in order.
///
/// The `privacy` section is the one place the replay does not compare the
/// recording line for line: Ferroan tells online status only for a local root
/// agent and `0` for every remote key, so the three cases the recording raised
/// `1` for are asserted against Ferroan's `0` and the divergence set pinned
/// against the recording, as the module doc gives. Every other case compares as
/// recorded.
#[test]
fn the_recorded_requests_say_what_the_recording_says() {
    let cases = ad_cases();
    let sections = ad_sections();
    let sources = ad_lsl_sources();
    let mut driven: Vec<&str> = Vec::new();
    let mut privacy_recorded_ones: Vec<&str> = Vec::new();
    for section in &sections {
        if section.name == "primwide" || section.name == "rig" {
            continue;
        }
        let own = ad_own_cases(&cases, section.name);
        let slices = ad_case_slices(section, &own);
        let reach = ad_reach_for(section.name);
        let seat = ad_seat_for(section.name);
        for (case, (start, lines)) in own.iter().zip(slices) {
            let source = &sources
                .iter()
                .find(|(name, _)| *name == case.name)
                .unwrap_or_else(|| panic!("the lsl holds no body for {}", case.name))
                .1;
            let frame = ad_scene_with(vec![ad_part()], &reach);
            if let Some((agent, first, last, child)) = &seat {
                ad_seat(&frame, *agent, first, last, *child);
            }
            let mut want: Vec<String> = section.says[start..start + lines]
                .iter()
                .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
                .collect();
            if section.name == "privacy" {
                // Ferroan's subset: every remote privacy key answers `0`, so a
                // recorded `1` is the divergence and a recorded `0` compares as
                // it stands. The key the case asks about is pinned by name and
                // the recording's own call text is checked against it, so the
                // divergence set below is a set of keys and not only of names.
                let pinned = Uuid::from_u128(ad_privacy_key(case.name)).to_string();
                assert!(
                    case.expr.contains(&pinned),
                    "the {} privacy case's call does not ask about the key this file \
                     pins for it ({pinned}); the case table and the pin's scene have \
                     diverged",
                    case.name
                );
                let recorded = ad_ds_data(&want, case)
                    .unwrap_or_else(|| panic!("the {} privacy case recorded no event", case.name))
                    .to_owned();
                match recorded.as_str() {
                    "1" => privacy_recorded_ones.push(case.name),
                    "0" => {}
                    other => panic!(
                        "the {} privacy case recorded a {other:?} that is neither 0 nor 1",
                        case.name
                    ),
                }
                let prefix = format!("{} ds ", case.name);
                for line in &mut want {
                    if line.starts_with(&prefix) {
                        *line = format!("{prefix}0");
                    }
                }
            }
            let got = ad_drive(&frame, &reach, &[source.as_bytes()], lines);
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
        "the replay drove nothing: every recorded source was skipped"
    );
    // The divergence set this file pins is exactly the set the recording raised
    // `1` for: a privacy case that moved to `0` or a new one that raised `1`
    // reddens here rather than silently comparing against a stale constant.
    let mut expected = AD_DIVERGENT_ONLINE.to_vec();
    expected.sort_unstable();
    let mut raised = privacy_recorded_ones;
    raised.sort_unstable();
    assert_eq!(
        raised, expected,
        "the privacy cases the recording raised 1 for are not the divergence set this file pins"
    );
    for name in &driven {
        let case = cases
            .iter()
            .find(|case| case.name == *name)
            .expect("named above");
        assert!(
            matches!(case.kind, "agentdata" | "userkey"),
            "{name} is not one of the two requests this row's door answers, so the replay is comparing something else"
        );
    }
}

/// The `primwide` section: both of its scripts in the one prim, driven together
/// in the order the section rez's them, read against the section's three lines —
/// the whole of it, every line and no line, in the order the recording carries.
///
/// The order is the pin's. The fan-out posts to the prim immediately and the
/// asker is the script that slept 100 ms before its own `llSay`, so the listener
/// hears the answer before the asker says the key it drew.
#[test]
fn the_primwide_prim_says_the_lines_the_recording_carries() {
    let sections = ad_sections();
    let sources = ad_lsl_sources();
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
    // section is the scene, because the case table's `primwide` rows name the
    // section and not a call.
    assert_eq!(
        primwide.prim, region.prim,
        "the primwide section ran in a prim the recording does not name as the region's"
    );
    let reach = ad_reach_for("region");
    let frame = ad_scene_with(vec![ad_pair_part()], &reach);
    if let Some((agent, first, last, child)) = ad_seat_for("primwide") {
        ad_seat(&frame, agent, &first, &last, child);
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
    let got = ad_drive(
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

// ── The three bounds ─────────────────────────────────────────────────────────

/// The per-script bound, witnessed from the side it can be witnessed from: 17
/// asks from one script, the inbox undrained, leave the six places held, the
/// waiters full at `OPEN_AGENT_REQUESTS_PER_SCRIPT - NAME_REQUEST_PLACES`, and
/// the 17th ask refused on `script.open-agent-requests` — while the account
/// queue, [`crate::name_requests::ACCOUNT_JOBS`] deep, holds the six and cannot
/// report, and the region's places bound cannot fire because the waiters never
/// reach [`NAME_REQUEST_WAITING`]. The queue's own state witnesses both, and
/// neither region counter is read here: the places bound's counter belongs to
/// another row's test, which raises it in this binary.
///
/// The 17th ask keeps the key its sleep owes and raises no event, because no job
/// is in flight for one to come back to — the answer the missing service gets,
/// minus its post. And answering one of the six lets the next waiter's job
/// through: the seventh ask's job, whose query is the seventh ask's own owed
/// key, arrives on the queue the way the pin's worker's `finally` gives its slot
/// back (`DrainAsyncQueue` 3516-3522 at Pin10).
#[test]
fn the_per_script_cap_refuses_the_seventeenth_ask_and_keeps_the_key() {
    // The counter is process-wide and libtest runs this binary in parallel:
    // see SCRIPT_OPEN_GUARD.
    let _counter_guard = SCRIPT_OPEN_GUARD
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let reach = ad_reach_for("region");
    let frame = ad_scene(&reach);
    let mut inbox = frame.account_inbox().expect("the frame holds the inbox");
    let before_script = ad_limit_hits(ferroan_diag::SCRIPT_OPEN_AGENT_REQUESTS);

    // The asks are of this fixture's own generated keys, because the cap counts
    // requests and not identities and the oracle pins no id past the offer's.
    // Each is a `DATA_BORN` ask for a key the reach does not carry, so every one
    // of the first 16 runs the account leg and leaves a job.
    let asks = OPEN_AGENT_REQUESTS_PER_SCRIPT + 1;
    let mut keys: Vec<Vec<u8>> = Vec::with_capacity(asks);
    for index in 0..asks {
        let answer = ad_call(
            &frame,
            SCENE_REQUEST_AGENT_DATA,
            vec![format!("00000000-0000-0000-0000-{index:012x}").into_bytes()],
            vec![3],
        );
        let key = match &answer {
            SceneAnswer::ValueDelayed {
                value: SceneValue::Key(key),
                sleep_ms,
                shout: None,
            } => {
                assert_eq!(
                    *sleep_ms, AD_SLEEP_MS,
                    "ask {index} did not carry the pin's 100 ms at 16832"
                );
                key.clone()
            }
            other => panic!("ask {index} is not the owed key: {other:?}"),
        };
        keys.push(key);
    }

    let stats = frame.name_request_stats();
    let waiters = OPEN_AGENT_REQUESTS_PER_SCRIPT - NAME_REQUEST_PLACES;
    assert_eq!(
        (stats.places, stats.waiters, stats.entered),
        (NAME_REQUEST_PLACES, waiters, NAME_REQUEST_PLACES),
        "17 asks left the cap holding {} places, {} waiters and {} entered, and the \
         open set is {} deep per script",
        stats.places,
        stats.waiters,
        stats.entered,
        OPEN_AGENT_REQUESTS_PER_SCRIPT
    );
    assert!(
        stats.waiters < NAME_REQUEST_WAITING,
        "the {} waiters reached the region's places bound of {}, so the bound could \
         fire from this drive",
        stats.waiters,
        NAME_REQUEST_WAITING
    );

    // The inbox holds exactly the six jobs the places let through, and no more.
    let mut jobs: Vec<AccountJob> = Vec::new();
    while let Ok(job) = inbox.try_recv() {
        jobs.push(job);
    }
    assert_eq!(
        jobs.len(),
        NAME_REQUEST_PLACES,
        "the inbox holds {} jobs, the places let {} through",
        jobs.len(),
        NAME_REQUEST_PLACES
    );
    assert!(
        inbox.try_recv().is_err(),
        "the inbox holds a seventh job the places never let through"
    );
    assert!(
        jobs.len() < crate::name_requests::ACCOUNT_JOBS,
        "the inbox holds {} of the account queue's {} jobs, so the account bound \
         could fire from this drive",
        jobs.len(),
        crate::name_requests::ACCOUNT_JOBS
    );

    // The 17th ask is the one past the per-script bound, and it is the one that
    // reports. The two region bounds are witnessed by the queue state above and
    // not by their counters: the places bound's counter belongs to another row's
    // test, which raises it in this binary, so a delta read here would race it.
    assert_eq!(
        ad_limit_hits(ferroan_diag::SCRIPT_OPEN_AGENT_REQUESTS),
        before_script + 1,
        "the {}th ask is the one past the per-script cap, and it is the one that reports",
        OPEN_AGENT_REQUESTS_PER_SCRIPT + 1
    );

    // Answering one job gives its place back and runs the next waiter's request:
    // the seventh ask — the first of the ten that waited, so `NAME_REQUEST_PLACES`
    // is its index — carrying the seventh ask's own query.
    let first = jobs.remove(0);
    frame
        .account_resolved(first, AccountAnswer::Facts(None))
        .expect("the frame takes the answer");
    let seventh = ad_job(&mut inbox, "the seventh ask's job");
    let seventh_query = Uuid::parse_str(
        std::str::from_utf8(&keys[NAME_REQUEST_PLACES])
            .expect("the owed key is the recording's utf-8"),
    )
    .expect("the seventh ask's owed key is a key");
    assert_eq!(
        seventh.query_id,
        *seventh_query.as_bytes(),
        "the job that arrived after the first answer is not the seventh ask's: the \
         queue is not FIFO, or the place was not given back to the next waiter"
    );
}

/// The open set's other half: a reset drops it. The control drive at the top of
/// this test answers the recorded `born_stranger` case's job the way the region's
/// worker does and the event lands — the script says its key and its answer. The
/// second drive stages the same case but holds the job, posts the reset's
/// `Request::ListenRelease` — the pin's `ReleaseScriptResources` clearing
/// `m_PendingDataserver` at 813 — and only then answers; the open set is gone,
/// so `open_agent_take` finds the query not owed, the fan-out skips the asker,
/// and the script hears its key and nothing else.
///
/// `docs/found/Q485.md` records the two ends the pin clears that Ferroan's drive
/// does not reach — a stop (723) and a crossing hold (739) — and this witnesses
/// the one the release hook does reach.
#[test]
fn a_reset_drops_the_open_set_and_the_answer_skips_its_asker() {
    let cases = ad_cases();
    let sections = ad_sections();
    let sources = ad_lsl_sources();
    let region = sections
        .iter()
        .find(|section| section.name == "region")
        .expect("the recording holds no region section");
    let reach = ad_reach_for("region");
    let born = sources
        .iter()
        .find(|(name, _)| *name == "born_stranger")
        .expect("the lsl holds no born_stranger body")
        .1
        .clone();
    let seat = ad_seat_for("region");

    // Phase A — the control: the recorded source, driven alone, its job answered
    // the way the worker answers it, against the recording's own two lines.
    let frame_a = ad_scene_with(vec![ad_part()], &reach);
    if let Some((agent, first, last, child)) = &seat {
        ad_seat(&frame_a, *agent, first, last, *child);
    }
    let born_case = cases
        .iter()
        .find(|case| case.name == "born_stranger")
        .expect("the case table holds no born_stranger case");
    let want_a = ad_case_says(region, &cases, born_case);
    assert_eq!(
        want_a.len(),
        2,
        "the control case is not a two-line event case"
    );
    let got_a = ad_drive(&frame_a, &reach, &[born.as_bytes()], 2);
    assert_eq!(
        got_a, want_a,
        "the control drive did not say what the recording says, so the reset drive below proves nothing"
    );

    // Phase B — the reset: the same source, the job held, the script released
    // mid-flight, and the answer landing for an asker the open set no longer
    // holds.
    let frame_b = ad_scene_with(vec![ad_part()], &reach);
    if let Some((agent, first, last, child)) = &seat {
        ad_seat(&frame_b, *agent, first, last, *child);
    }
    let thread = frame_b
        .script_thread_handle()
        .expect("the frame is running")
        .blocking_wait()
        .expect("the handle answers")
        .expect("the frame started a script thread");
    thread
        .set_region_clock(Some(AD_T0))
        .expect("the clock freezes");
    let (tx, rx) = std::sync::mpsc::channel();
    let mut inbox = frame_b.account_inbox();
    let mut says: Vec<String> = Vec::new();
    let sender = tx.clone();
    let sink: RegionSink = Box::new(move |note| {
        let _ = sender.send(note);
    });
    let item = RegionScriptItem {
        item_id: Uuid::from_u128(AD_ITEM),
        part_id: Uuid::from_u128(AD_PRIM),
        asset_id: Uuid::nil(),
    };
    let outcome = frame_b
        .start_region_script(item, born.as_bytes(), true, sink, shipped_layout())
        .expect("the start posts")
        .blocking_wait()
        .expect("the start answers");
    assert!(
        matches!(outcome, RegionScriptOutcome::Started { .. }),
        "the recorded script did not start: {outcome:?}"
    );

    let deadline = Instant::now() + AD_WAIT;
    let mut tick = 0u64;
    let mut held: Option<AccountJob> = None;
    let mut released = false;
    let mut answered = false;
    let mut quiet: Option<Instant> = None;
    loop {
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
        // Hold the job the moment it lands: the reset below must drop an open
        // set that holds it, and the answer must land after the drop.
        if held.is_none()
            && let Some(inbox) = inbox.as_mut()
            && let Ok(job) = inbox.try_recv()
        {
            held = Some(job);
        }
        // Once the script has said its key and the job is held, post the reset.
        if !released && held.is_some() && says.iter().any(|s| s == "born_stranger key") {
            let (rtx, rrx) = std::sync::mpsc::channel();
            frame_b
                .request(Request::ListenRelease {
                    item: Some(Uuid::from_u128(AD_ITEM)),
                    forget: false,
                    reply: rtx,
                })
                .expect("the frame is running");
            rrx.recv_timeout(AD_WAIT).expect("the release did not land");
            released = true;
        }
        // After the drop, answer the held job: the open set is gone, so the
        // fan-out skips the asker and the script hears nothing more.
        if released
            && !answered
            && let Some(job) = held.take()
        {
            frame_b
                .account_resolved(job, AccountAnswer::Facts(None))
                .expect("the frame takes the answer");
            answered = true;
        }
        if answered {
            if quiet.is_none() && !says.is_empty() {
                quiet = Some(Instant::now() + Duration::from_millis(300));
            }
            if let Some(until) = quiet
                && Instant::now() >= until
            {
                break;
            }
        }
        assert!(
            Instant::now() < deadline,
            "the reset drive hung before the answer landed: {says:?}, released={released}, answered={answered}"
        );
        tick += 1;
        let report = thread
            .set_region_clock(Some(AD_T0 + tick * AD_STEP_MS))
            .expect("the pump runs");
        assert!(!report.capped, "the pump hit a cap");
        std::thread::sleep(AD_TICK);
    }
    assert_eq!(
        says,
        vec!["born_stranger key".to_owned()],
        "the reset dropped the open set, so the answer's asker is skipped by the \
         fan-out and the script hears only the key it was already owed — the event \
         the control drive above landed is the one this drive must not"
    );
}

/// The rig's six calls through the door, against the sleeps the recording's rig
/// section measured. Each call's owed key carries the sleep the pin's body left
/// on it — 100 ms for the request that goes to the lookup, none for the empty
/// name and the name the here-scan finds — and the job count beside each says
/// which leg ran: the parse refusal, the presence leg and the empty name leave
/// the frame nothing to answer.
///
/// This is the sleep witness the recording's rig section is, re-measured on the
/// door the pin measured on: `AgentData.cs` 779-790 makes each call on the
/// script's own API object and reads the sleep off `NextWakeup`, asserting it
/// against the expected value before the rig records it.
#[test]
fn the_rig_door_owes_the_sleeps_the_recording_measured() {
    let sections = ad_sections();
    let rig = sections
        .iter()
        .find(|section| section.name == "rig")
        .expect("the recording holds no rig section");
    let sleep_of = |name: &str| {
        rig.sleeps
            .iter()
            .find(|(case, _)| case == name)
            .unwrap_or_else(|| panic!("the rig section holds no {} sleep", name))
            .1
    };

    let reach = ad_reach_for("region");
    let frame = ad_scene(&reach);
    let mut inbox = frame.account_inbox().expect("the frame holds the inbox");
    ad_seat(
        &frame,
        AD_RESIDENT,
        AD_RESIDENT_FIRST,
        AD_RESIDENT_LAST,
        false,
    );

    // `userkey_absent`: a name the here-scan finds nobody for, so 21052's delay
    // runs and the lookup leaves the frame.
    let answer = ad_call(
        &frame,
        SCENE_REQUEST_USER_KEY,
        vec![b"Absent Person".to_vec()],
        Vec::new(),
    );
    ad_assert_owed_key(answer, "userkey_absent", sleep_of("userkey_absent"));
    let job = ad_job(&mut inbox, "userkey_absent's lookup");
    assert_eq!(
        job.query,
        AccountQuery::UserKey("Absent".to_owned(), "Person".to_owned()),
        "the absent name did not split into the two words 21016-21019 compares"
    );

    // `userkey_here`: a name the here-scan finds — the seated resident — so the
    // sleep is none and the lookup still leaves the frame (21022 runs it for an
    // avatar the region holds).
    let answer = ad_call(
        &frame,
        SCENE_REQUEST_USER_KEY,
        vec![format!("{AD_RESIDENT_FIRST} {AD_RESIDENT_LAST}").into_bytes()],
        Vec::new(),
    );
    ad_assert_owed_key(answer, "userkey_here", sleep_of("userkey_here"));
    let job = ad_job(&mut inbox, "userkey_here's lookup");
    assert_eq!(
        job.query,
        AccountQuery::UserKey(AD_RESIDENT_FIRST.to_owned(), AD_RESIDENT_LAST.to_owned()),
        "the here-scanned name did not split into the seated resident's two words"
    );

    // `userkey_empty`: the empty name returns at 21011 without drawing a query,
    // so the answer is the empty key itself and nothing is owed, no event raised
    // and no job left.
    let answer = ad_call(&frame, SCENE_REQUEST_USER_KEY, vec![Vec::new()], Vec::new());
    match answer {
        SceneAnswer::Value(SceneValue::Key(key)) => assert!(
            key.is_empty(),
            "the empty name answered {:?}, not the empty key 21011 returns",
            key
        ),
        other => panic!("userkey_empty answered {other:?}, not the immediate empty key"),
    }

    // `agentdata_absent`: the stranger's `DATA_BORN`, which goes to the account
    // behind 16832's unconditional sleep.
    let answer = ad_call(
        &frame,
        SCENE_REQUEST_AGENT_DATA,
        vec![ad_key_text(AD_STRANGER)],
        vec![3],
    );
    ad_assert_owed_key(answer, "agentdata_absent", sleep_of("agentdata_absent"));
    let job = ad_job(&mut inbox, "agentdata_absent's lookup");
    assert_eq!(
        job.query,
        AccountQuery::Facts(Uuid::from_u128(AD_STRANGER), 3),
        "the stranger's born ask did not leave the frame as a facts job"
    );

    // `agentdata_malformed`: the parse refusal at 16770-16774 keeps the key and
    // the sleep and posts the empty answer during the call, leaving no job.
    let answer = ad_call(
        &frame,
        SCENE_REQUEST_AGENT_DATA,
        vec![b"not-a-key".to_vec()],
        vec![2],
    );
    ad_assert_owed_key(
        answer,
        "agentdata_malformed",
        sleep_of("agentdata_malformed"),
    );

    // `agentdata_local`: the local resident's `DATA_ONLINE`, answered by the
    // presence leg inside the call behind 16832's sleep, leaving no job.
    let answer = ad_call(
        &frame,
        SCENE_REQUEST_AGENT_DATA,
        vec![ad_key_text(AD_RESIDENT)],
        vec![1],
    );
    ad_assert_owed_key(answer, "agentdata_local", sleep_of("agentdata_local"));

    // The parse refusal, the presence leg and the empty name left nothing: the
    // inbox holds exactly the three lookups the rig's three async cases posted.
    assert!(
        inbox.try_recv().is_err(),
        "the rig's synchronous legs left a job for the account worker"
    );
}

/// The cache tripwire the recording's three `cache` lines ask for. Ferroan
/// caches neither lookup, so two identical `DATA_BORN` calls for the same
/// account leave two jobs with two distinct queries — the pin's
/// `UserAccountCache` would have answered the second from the first's entry for
/// the length of `CACHE_EXPIRATION_SECONDS` (3600, `UserAccountCache.cs` 38),
/// and the recording pins that time so a cache Ferroan ever adds has to answer
/// for it or redden here.
#[test]
fn ferroan_caches_neither_lookup_and_two_calls_leave_two_jobs() {
    // The counter is process-wide and libtest runs this binary in parallel:
    // see SCRIPT_OPEN_GUARD.
    let _counter_guard = SCRIPT_OPEN_GUARD
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let reach = ad_account_reach();
    let frame = ad_scene(&reach);
    let mut inbox = frame.account_inbox().expect("the frame holds the inbox");
    let before = ad_limit_hits(ferroan_diag::SCRIPT_OPEN_AGENT_REQUESTS);

    let first = ad_call(
        &frame,
        SCENE_REQUEST_AGENT_DATA,
        vec![ad_key_text(AD_ACCOUNT)],
        vec![3],
    );
    let second = ad_call(
        &frame,
        SCENE_REQUEST_AGENT_DATA,
        vec![ad_key_text(AD_ACCOUNT)],
        vec![3],
    );
    ad_assert_owed_key(first, "the first born call", AD_SLEEP_MS);
    ad_assert_owed_key(second, "the second born call", AD_SLEEP_MS);

    let job1 = ad_job(&mut inbox, "the first born job");
    let job2 = ad_job(&mut inbox, "the second born job");
    assert_ne!(
        job1.query_id, job2.query_id,
        "the two calls drew one query: Ferroan cached the first answer, and the \
         recording's cache lines are no longer a tripwire"
    );
    assert_eq!(
        job1.query, job2.query,
        "the two calls did not ask the same account for the same code"
    );
    assert!(
        inbox.try_recv().is_err(),
        "a third job the two calls never posted arrived on the queue"
    );
    assert_eq!(
        ad_limit_hits(ferroan_diag::SCRIPT_OPEN_AGENT_REQUESTS),
        before,
        "two calls hit the per-script cap of {}, which is far above two",
        OPEN_AGENT_REQUESTS_PER_SCRIPT
    );
}
