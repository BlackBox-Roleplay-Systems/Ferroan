// Copyright (c) Contributors, http://opensimulator.org/
// See CONTRIBUTORS.TXT for a full list of copyright holders.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//     * Redistributions of source code must retain the above copyright
//       notice, this list of conditions and the following disclaimer.
//     * Redistributions in binary form must reproduce the above copyright
//       notice, this list of conditions and the following disclaimer in the
//       documentation and/or other materials provided with the distribution.
//     * Neither the name of the OpenSimulator Project nor the
//       names of its contributors may be used to endorse or promote products
//       derived from this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE DEVELOPERS ``AS IS'' AND ANY
// EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
// WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE CONTRIBUTORS BE LIABLE FOR ANY
// DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
// (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
// LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
// ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
// SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.ScriptEngine.YEngine/MMRScriptTokenize.cs
//   Source/OpenSim.Region.ScriptEngine.YEngine/MMRScriptObjCode.cs
//   Source/OpenSim.Region.ScriptEngine.YEngine/MMRScriptCodeGen.cs
//   Source/OpenSim.Region.ScriptEngine.YEngine/MMRScriptCompValu.cs
//   Source/OpenSim.Region.ScriptEngine.YEngine/MMRScriptReduce.cs
//   Source/OpenSim.Region.ScriptEngine.YEngine/XMRInstAbstract.cs
//     SendArrays, RecvArrays, SendObjValue, RecvObjValue and String2SysType
//   Source/OpenSim.Region.ScriptEngine.Shared/LSL_Types.cs
//     list.Size
//   Source/OpenSim.Region.ScriptEngine.YEngine/XMRHeapTracker.cs
//     HeapTrackerObject.Size
//   OpenSim-NGC/OpenSim-Tranquillity @ 41f18f983bb2bfc82e033fed410d361ba57d5aa4
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! YEngine token stream, source hash, object-file header, global slots and
//! the MigrateOut value codec.
//!
//! [`assign_global_slots`] gives an ordinary global the slot `globalVarNames`
//! records. [`read_migrate_arrays`] reads the eleven arrays `SendArrays`
//! writes, and [`MigrateArrays::get`] returns the value at one of those slots.
//! [`MigrateReader`] keeps one reference table across an earlier value and the
//! arrays. [`MigrateWriter`] writes those arrays back: `SendObjValue` and
//! `SendArrays` over the same two tables, without stack frames. [`ScriptThread`] starts one script thread and joins it. That
//! thread opens [`Executor`] and runs its one chunk. A full mailbox refuses
//! that chunk before it is copied. [`ScriptThread::run_script`]
//! runs the default script on that thread, and
//! [`ScriptThread::run_script_says`] runs it while recording every `ll.Say`
//! line it makes, and [`ScriptThread::region_start`] opens one fresh region
//! start of a loaded prim's LSL item there too and keeps that instance by
//! item id, as the pin keeps its interpreter. The thread drives those
//! sessions itself, as the pin's master scheduler loop does: a sleep parks
//! the session on the thread's own sleep heap, unfinished work goes back on
//! its own run queue, a parcel-paused session is never driven, every drive's
//! says go to the session's [`RegionSink`] once, and
//! [`ScriptThread::region_state`] reads the last drive's record. A fired
//! timer wake posts the session's `timer` event (P4.6),
//! [`ScriptThread::post_listen`] posts a listen event to a held session,
//! [`ScriptThread::session_state`] reads the timer state back, and
//! [`ScriptThread::set_region_clock`] freezes the clock for verification. A
//! command is refused once 64 are already waiting, and the source is copied
//! only after the queue accepts it. An evaluation, the default script and a
//! region start use that same refusal. A preempted
//! script counts toward the run queue, and a resume waits until that script
//! is not still asleep. A sleep leaves the run queue and returns when the
//! injected wake passes.
//! [`ScriptThread::run_quanta`] runs one slice on that thread.
//! With the crate's `conformance` feature on, `ScriptThread::run_conformance`
//! runs one conformance script on that thread through the shim's test-only
//! host and records the script's last returned value (P4.28a1, P4.28a2,
//! P4.28a5); the `ConformanceCase` argument carries the pinned case whose
//! registrations the run adds (P4.28a4, P4.28a5), and
//! `set_conformance_coroutine_finally` sets the process-wide
//! coroutine-finally flag the pinned suite's second require configuration
//! runs under (P4.28a3). The record is private:
//! `ConformanceRun::passes` is the verdict, the comparison the pinned suite
//! makes, which reads the value up to its first NUL byte, and
//! `ConformanceRun::value` hands out the whole record for a probe. The
//! default library carries neither the command nor the native entries, and
//! neither does that type.
//! [`EventQueue`] holds 64 events, drops the next ordinary one, and takes the
//! oldest first; each [`PostedEvent`] carries the detect array it posts, and
//! the array survives the push and the pop. [`DetectVars`] holds the detect
//! records one posted event carries: a touch event carries one record and a
//! link message the empty array, and an out-of-range read answers the invalid
//! defaults, touch face −1 and touch ST and UV (−1, −1, 0) (P4.5).
//! Refusals stand at the native boundary (Q255). A memory grow request past
//! [`MEMORY_LIMIT_BYTES`] is carried through to the boundary operation:
//! [`ScriptThread::memory_grow`] refuses it at the entry, before the source is
//! copied, and the wrapper refuses it again before the memory call. A clock
//! pair that holds a NaN or an infinity is refused by [`ScriptThread::run_script`]
//! before the native call. A queue post past a cap is dropped by [`EventQueue`].
//! The `script-fuzz` binary reads one input from stdin within the [`CHUNK_BYTES`]
//! bound, refuses an oversize input before dispatch, drives these refusals, and
//! restricts its own eval case to bounded straight-line arithmetic; `cargo xtask
//! check` compiles it.
//! [`ListenManager`] holds the region's listens and delivers
//! chat to them under the shipped caps (P4.7), and the P4.19c recording is
//! its pass. Q836 (P4.F3.3a) gave it one owner and one route: the region
//! frame runs the match on the frame thread, and a matched event leaves
//! through [`ListenSink`] to [`ScriptThread::post_listen`], which never
//! waits, so the frame never waits for the script thread.
//! The memory account runs on that thread. Ordinary evaluation installs the
//! memory functions, and the mailbox copies a source only after its one slot
//! is free. The script stats account runs there too:
//! [`ScriptThread::rez_script`] times the default script's `state_entry` and
//! keeps it counted, and [`ScriptThread::report`] writes `ActiveScripts`,
//! `ScriptMS` and `ScriptEps`.
//! [`OsslGate`] reads the `[OSSL]` keys the way the pin's `OsslGate.cs`
//! does: the master switch, the threat maximum, and the `Allow_` and
//! `Creators_` lines. A denied call carries the pin's exact text; the `os*`
//! bodies that throw it are later rows, and this row's [`NoWorld`] grants no
//! role token.
//! Unsafe is allowed only in the executor module.

#![deny(unsafe_code)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

mod codec;
mod detect;
mod error;
mod events;
#[allow(unsafe_code)]
mod executor;
mod framework_gzip;
mod framework_text;
mod functions;
mod halcyon;
mod json;
mod key_value;
mod lane;
mod link_message;
mod listens;
mod mindelay;
mod number;
mod object;
mod ossl_gate;
mod part_facts;
mod permissions;
mod routing;
mod runtime;
mod scene;
mod sensors;
mod service;
mod sleeps;
mod slots;
mod snapshot;
mod state_doc;
mod stats;
mod teleport_throttle;
mod thread;
mod throttles;
mod timers;
mod tokenize;
mod touchcollision;
mod wallclock;
mod write;
mod xstate;
mod zlib_deflate;

// The `script.replace-chars` refusal counter is process-global, and two
// tests drive a refusal past that cap: the entry test in `functions` and
// the engine-path test in `executor`. Each holds this lock across the
// read-call-read of the counter, so the delta either asserts is its own
// and neither can be moved by the other's refusal. A poisoned hold is
// taken as it stands: the test that panicked under it has already failed,
// and the next one still gets its own delta.
#[cfg(test)]
static REPLACE_REFUSAL_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
fn hold_replace_refusal_lock() -> std::sync::MutexGuard<'static, ()> {
    REPLACE_REFUSAL_TEST_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub use codec::{MigrateArrays, MigrateReader, Value, Values, migrate_text, read_migrate_arrays};
pub use detect::{
    DETECT_TYPE_ACTIVE, DETECT_TYPE_AGENT, DETECT_TYPE_OS_NPC, DETECT_TYPE_PASSIVE,
    DETECT_TYPE_SCRIPTED, DETECT_ZERO_ROTATION, DetectRecord, DetectVars, NIL_KEY,
    RestoredDetectRecord, TOUCH_INVALID_FACE, TOUCH_INVALID_TEXCOORD,
};
pub use executor::{
    ASSET_BYTES, CHANGED_REGION_START, CHUNK_BYTES, DEFAULT_MEMORY_LIMIT, ExecError, Executor,
    HeadOutcome, HostSay, HostScriptRun, MEMORY_LIMIT_BYTES, MemoryFault, MemoryGrow, MemoryHost,
    MemoryPair, PERMS_EVENTS, PERMS_KEY_BYTES, PERMS_SAYS, PERMS_SLICES, PermsRun, QUANTA_RESUMES,
    QuantaRun, RanEvent, RegionStart, RotationArithmetic, SAY_LIST_BYTES, SAY_LIST_COUNT,
    START_SAY_BYTES, START_SAYS, STATE_BYTES, UrlHost, UrlRequestAnswer, admit_asset_len,
    admit_memory_grow, admit_source_len, admit_state_len, force_rotation_arithmetic,
    rotation_arithmetic,
};
#[cfg(feature = "conformance")]
pub use executor::{ConformanceCase, ConformanceRun, set_conformance_coroutine_finally};
/// The golden-fixture harness over the engine's `restoreState`: test-only,
/// behind the crate's `golden-fixtures` feature, so an ordinary library
/// consumer has no off-thread entry to the engine (D6 keeps it on the
/// script thread). [`ScriptThread`] reaches the saved-thread entries through
/// its own command loop.
#[cfg(feature = "golden-fixtures")]
pub use executor::{
    EVENT_MOVING_START, RUN_FAULT, RUN_NOT_RUN, RUN_OK, RUN_PREEMPTED, RUN_REFUSED,
    RUN_STATE_CHANGE, SavedRegisters, SavedRun, SavedThread,
};
pub use halcyon::{CodecError, CodecHost, CodecParam, iw_string_codec};

pub use error::Failure;
pub use events::{
    ControlPost, DamageAdjust, DamageEventKind, DamagePost, DataserverPost, EVENT_QUEUE_DEPTH,
    EVENT_RETAIN, EventQueue, HttpRequestPost, HttpResponsePost, LinkMessagePost, LinksetDataPost,
    ListenPost, OTHER_ANSWER_LIMIT, ObjectCollisionRoot, ObjectCollisionRoute, ObjectEvent,
    ObjectPost, ObjectTouchPart, ObjectTouchRoute, POST_DATA_BYTES, POST_DATASERVER_BYTES,
    POST_DETECT_KEY_BYTES, POST_DETECT_NAME_BYTES, POST_DETECT_RECORDS, POST_HTTP_BODY_BYTES,
    POST_HTTP_REQUEST_BODY_BYTES, POST_KEY_BYTES, POST_LINK_TEXT_BYTES, POST_LINKSET_BYTES,
    POST_LISTEN_NAME_BYTES, POST_MESSAGE_BYTES, POST_NAME_BYTES, PostRef, Posted, PostedEvent,
    PostedQueue, RemoteDataPost, RestoredEvent, RestoredParam, SensorEvent, SensorPost,
    SessionPost, TargetEvent, TargetPost,
};
pub use functions::{
    IW_FORMAT_OVER_LIMIT_SHOUT, IwFormatOutcome, IwInt, IwList, IwListError, IwParseError,
    ListSortError, LslValue, NO_ENVIRONMENT_DAY_FRACTION, RegexCall, RegexListEntry, RegexOutcome,
    Shout, apparent_time_seconds, apparent_time_string, camera_aspect, camera_fov, cast_to_int,
    convert_to_double, convert_to_number_body, convert_to_single, dotnet_long_date,
    dotnet_long_time, escape_url, float_text, float_to_integer, iw_format_string_with,
    iw_list_includes_elements, iw_list_remove_duplicates, iw_list_remove_elements, iw_match_list,
    iw_match_string, iw_parse_string2_list, iw_reverse_list, ll_list_sort, ll_list_sort_strided,
    ll_sort_list_strided, ordinal_index_of, os_format_string, pst_wallclock_at, pst_wallclock_now,
    single_text, strict_utf8_text, strict_utf8_text_with_unpaired, string_to_bytes_no_term,
    try_parse_double, try_parse_float_component, try_parse_integer, uuid_try_parse,
};
pub use json::{
    Element, JSON_ARRAY, JSON_DEPTH, JSON_FALSE, JSON_INVALID, JSON_NULL, JSON_NUMBER, JSON_OBJECT,
    JSON_STRING, JSON_TRUE, JsonThrow, Specifier, json_2_list, json_get_value, json_value_type,
};
// Q372: the value side of the `llHTTPRequest` option lists spells a float
// with .NET's shortest round-trip (`LSLList.ToString` → `float.ToString`),
// and the frame's handler runs that spelling out of this crate.
pub use lane::{
    ASYNC_WORKERS, LaneAnswer, LaneArg, LaneBody, LaneEvent, LaneFault, LaneKind, LaneMode,
    LaneOutcome, LaneRegistration, LaneStats, SERVICE_CALL_THREADS, SERVICE_CALL_TIMEOUT_MS,
    SERVICE_THREAD_IDLE_MS,
};
pub use listens::{
    CHAT_DEBUG_CHANNEL, CHAT_DIRECT, CHAT_OWNER, CHAT_REGION, CHAT_SAY, CHAT_SHOUT, CHAT_WHISPER,
    Chat, DEFAULT_MAX_LISTEN_EVENTS_PER_SECOND, DEFAULT_MAX_LISTENS_PER_REGION,
    DEFAULT_MAX_LISTENS_PER_SCRIPT, DEFAULT_SAY_DISTANCE, DEFAULT_SHOUT_DISTANCE,
    DEFAULT_WHISPER_DISTANCE, LISTEN_FILTER_BYTES, LISTEN_REGEX_TIMED_OUT_NOTICE,
    LISTEN_TEXT_BYTES, ListenEvent, ListenHost, ListenLimits, ListenManager, ListenSink,
    OS_LISTEN_REGEX_MESSAGE, OS_LISTEN_REGEX_NAME,
};
pub use number::format_f32;
pub use object::{Global, HEADER_STRING, Header, OBJECT_BYTES, VERSION, read_header};
pub use ossl_gate::{
    CallContext, GateFacts, ItemFacts, LandFacts, NoWorld, OSSL_FUNCTION_BYTES, OSSL_FUNCTIONS,
    OSSL_LIST_ENTRIES, OsslConfigError, OsslError, OsslGate, OsslWorld, ThreatLevel,
    parse_openmetaverse_uuid,
};
pub use routing::{
    Engine, EngineLayout, REFUSAL_REASON_BYTES, Refusal, RezRouting, SaveTarget, StartRouting,
    YENGINE_ONLY_ROUTE, apply_save_target, choice_from_flags, header_engine, parse_save_target,
    refuse_yengine_only, refuse_yengine_only_if, resolve_engine, save_target_here,
    with_save_target, yengine_only,
};
pub use runtime::{DamageHandoff, HttpReleaseHook, ObjectScriptStats, ScriptTotals, SharedRuntime};
pub use scene::{
    ListValue, SceneAnswer, SceneArgs, SceneBridge, SceneCall, SceneOwner, SceneValue, SessionId,
    charge_answer_items,
};
/// The scene-call function ids (Q432c), generated from the binding markers
/// by build.rs from the one scan the pure ids and the shim's enums come
/// from. The region frame's scene-call handler matches on these, and the
/// generated dispatch in the executor module reads them through the same
/// module, so the frame and the shim cannot drift from the markers. The
/// module also carries the master-switch test the scene entry runs for the
/// ids whose pin bodies open with the gate, generated from the same scan
/// (Q545): the entry's frameless path runs it where the dispatch never runs.
pub mod scene_ids {
    include!(concat!(env!("OUT_DIR"), "/ferroan_scene_ids.rs"));
}
/// The prim facts a service-lane email body asks the frame for (Q370), and the
/// seat the frame installs to answer them: `docs/decisions/D-Q370-service-lane-prim-facts-request.md`.
pub use part_facts::{LOCAL_PRIM_CAP, PartFacts, PartFactsAsk};
/// The service door (Q273a): the region's services a lane body reaches, and the
/// per-session box the thread makes one of at a region start. The key-value
/// reaches Q445's bodies read through ride the same trait, with their
/// [`KvDoorError`]. The URL bridge's seat and source (Q844a) carry the same
/// shape: region state, one box per session.
pub use service::{
    EMAIL_POST_BYTES, EmailSend, KvDoorError, ServiceDoor, ServiceDoorSource, ServiceHost,
    ServiceMail, UrlHostSource, UrlSeat,
};
pub use slots::{GlobalArray, assign_global_slots, state_names};
pub use snapshot::{SNAPSHOT_BYTES, snapshot_globals};
// P4.24c (Q279): the YEngine state document — the XML wrapper around the
// snapshot blob and the refusal of a snapshot that carries stack frames.
// P4.25b (Q283): the write side — `write_xml_state` and its inputs.
pub use state_doc::{
    DecodeFailure, DetectParam, FrameRefusal, HandlerState, LoadFailure, LoadedState,
    MIGRATION_VERSION, ParamValue, QueuedEvent, SNAPSHOT_FRAMES_ROUTE, STATE_DETECT_RECORDS,
    STATE_DOC_BYTES, STATE_EVENT_PARAMS, STATE_LIST_DEPTH, STATE_PLUGIN_ENTRIES,
    STATE_QUEUE_EVENTS, STATE_VALUES, StateDocument, StatePermissions, StateValue, WriteEvent,
    XmlState, decode as decode_snapshot, load_snapshot, parse as parse_state_doc, write_xml_state,
};
pub use stats::{
    FrameTicks, PHYSICS_STEP_MS, REGION_OBJECT_CAPACITY, RegionClock, RegionInputs, RegionReport,
    STATS_ID_ACTIVE_SCRIPTS, STATS_ID_SCRIPT_EPS, STATS_ID_SCRIPT_MS, ScriptInputs, ScriptWire,
    VIEWER_SLOT_ACTIVE_PRIM, VIEWER_SLOT_ACTIVE_SCRIPTS, VIEWER_SLOT_AGENT_MS,
    VIEWER_SLOT_AGENT_UPDATES, VIEWER_SLOT_AGENTS, VIEWER_SLOT_CHILD_AGENTS, VIEWER_SLOT_FRAME_MS,
    VIEWER_SLOT_IMAGE_MS, VIEWER_SLOT_IN_PACKETS_PER_SECOND, VIEWER_SLOT_NET_MS,
    VIEWER_SLOT_OTHER_MS, VIEWER_SLOT_OUT_PACKETS_PER_SECOND, VIEWER_SLOT_PENDING_DOWNLOADS,
    VIEWER_SLOT_PENDING_UPLOADS, VIEWER_SLOT_PHYSICS_FPS, VIEWER_SLOT_PHYSICS_MS,
    VIEWER_SLOT_PHYSICS_STEP_MS, VIEWER_SLOT_SCRIPT_EPS, VIEWER_SLOT_SCRIPT_MS,
    VIEWER_SLOT_SIM_FPS, VIEWER_SLOT_SIM_SPARE_MS, VIEWER_SLOT_TIME_DILATION,
    VIEWER_SLOT_TOTAL_PRIM, VIEWER_SLOT_UNACKED_BYTES, VIEWER_STAT_IDS, reported_viewer_stats,
    script_sim_stats_packet, script_stat_blocks, script_stats, sim_stats_message,
};
/// The `ll` teleport throttle (Q482d, P4.G9.8d): the pin's per-script token
/// bucket over its three `ll` teleport functions, with its burst, its refill
/// and its lockout, on a clock the caller supplies so a test can freeze it and
/// a replay can inject it. The three functions themselves are not bound on
/// this branch; Q482b owns them.
pub use teleport_throttle::{
    SL_TELEPORT_BURST, SL_TELEPORT_LOCKOUT_MS, SL_TELEPORT_REFILL_MS, TeleportCall,
    TeleportThrottle,
};
pub use thread::{
    BoundedSave, COMMAND_QUEUE, DEBUG_CHANNEL, DamageLaneFactory, DocumentStart, MIN_DELAY_EVENTS,
    MIN_TIMER_INTERVAL_SECONDS, PERMS_SESSIONS, POSTED_EVENTS, PostedEvents, PostedObjectEvent,
    PostedOutcome, REGION_HELD, REGION_PUMP_DRIVES, REGION_PUMP_PASSES, REZZED, RUN_QUEUE,
    RegionDelay, RegionEvent, RegionNote, RegionPump, RegionSink, RestoreRouting, RezError,
    RezLaneFactory, RunState, SAVE_BOUND, SLEEP_HEAP, SavedLifecycle, SavedScript, Schedule,
    ScheduleError, ScriptLifecycle, ScriptThread, ScriptUnload, SessionState, Sleeping, StatsError,
    THREAD_NAME, TICK_FREQUENCY, TOUCH_INTERVAL_MS, ThreadError, TransferLaneFactory, Wake,
};
pub use throttles::{EngineThrottleError, EngineThrottles};
pub use tokenize::{
    MAX_NAME_LEN, MAX_STRING_LEN, SOURCE_CHARS, Stream, Token, source_hash, tokenize,
};
pub use wallclock::{
    WallNow, WallclockZone, ZoneLookup, date_text, gmt_seconds, lookup_zone, time_of_day_hours,
    time_of_day_seconds, timestamp_text, unix_seconds, unix_time_since_epoch_secs,
    wallclock_seconds,
};
pub use write::{ArrayData, Encode, ListData, MigrateWriter, write_migrate_arrays};
pub use xstate::{
    DOCUMENT_BYTES, DOCUMENT_DEPTH, DocumentError, EntryRefusal, EnvelopeRefusal, Outcome,
    OutcomeKind, PHLOX_ENVELOPE_ROUTE, Perms, Plan, plan_document,
};
