// Copyright (c) 2026 Legion Builds
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/PhloxListenManager.cs
//   (the rate constants and fields, the constructor's cap normalisation,
//   Add, DeliverChat, IsRateLimited and PostListenEvent)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a.
// This port remains available under MPL-2.0 and forms part of Ferroan's
// GPL-3.0-or-later work. The recording and the replay below are new Ferroan
// code; the recording side of the tests is Q259's.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors.
// SPDX-License-Identifier: MPL-2.0

//! The P4.7 listen manager and the P4.19c recording it is checked against.
//!
//! [`ListenManager`] is `PhloxListenManager`. [`ListenManager::add`] is
//! `Add`: it registers one listen with its filters, hands back the lowest
//! handle the script does not hold, returns the handle an active listen of
//! the same filters already holds, and refuses with -1 at the caps.
//! [`ListenManager::deliver_chat`] is `DeliverChat`, and the chain a
//! delivered chat runs is the order Phlox applies it: the listen is active,
//! the channel, the speaker's prim (a prim does not hear its own chat), the
//! distance when the chat is ranged, then the ordinal-exact name, key and
//! message filters (an empty name, an empty message and the zero key are
//! wildcards), then the rate cap, and only then the post. The exact range is
//! outside it: the range test is `>=` on the squared distance, so a speaker
//! exactly at the range is not heard. A matched listen is queued as a
//! `listen` event carrying the channel, the speaker's name, key and message,
//! and `listen` is not an overflow event, so it counts toward the script's
//! 64.
//!
//! The caps are the shipped ones the row names: 64 per script and 1000 per
//! region (`[LL-Functions]`; the code defaults are 65 and 1000), and 20
//! listen events a second per script (the code default; the ini key ships
//! commented, and 0 or below delivers them all as YEngine does with no
//! per-script rate). A cap below 1 means no limit — normalised to the
//! reference's signed maximum 2,147,483,647, the domain the signed handle
//! lives in — and a region cap below the script cap is raised to it, as
//! the constructor does. Every refusal and every drop reports through
//! `ferroan_diag` (`script.listen-per-script`, `script.listen-per-region`,
//! `script.listen-rate`).
//!
//! The pin caps no listen text: `Add` keeps the script's name and message
//! filters as they are, and `PostListenEvent` copies the speaker name and
//! message with no cap. Ferroan bounds both at the outbound object-chat
//! limit — 1,024 UTF-8 bytes per filter argument
//! (`script.listen-filter-bytes`) and per delivered speaker name or message
//! (`script.listen-text-bytes`) — and reports every refusal and drop.
//!
//! YEngine's `WorldCommModule.TryEnqueueMessage` compares the name and
//! message before the distance and has no per-script rate. That order is
//! recorded on P4.7 and is not ported. The recording carries an actual
//! YEngine listener beside the Phlox one: it hears the just-inside say and
//! misses the say at exactly the 20 m range, so both engines' agreement on
//! the exact range is in the file, not only argued. The viewer path still
//! delivers at that distance (`ChatModule.cs` 451); that difference is pin
//! behaviour to keep and is not a script-listen tolerance.
//!
//! What is not here, and where it comes from: `llListen`, `llListenControl`,
//! `llListenRemove` and `osListenRegex` are P4.F3.3 (Q366); removal and the
//! reset release are P4.11 (Q245); the saved-listen restore is P4.13c
//! (Q249); `llRegionSayTo`'s destination is P4.F3.2 (Q365); the scene wiring
//! that feeds the builtins' chat and the scene's positions here, including
//! the worn-attachment fold, is P4.F3.1 (Q364); the rate cap's log runs
//! (`CapRun`) are the diag readout's. This row adds [`ListenRouter`], the
//! region-owned manager and the per-script event queues the channel-0
//! object say path (`deliver_script_say` in `ferroan-client`) delivers
//! through: the router has one owner and is `Send` so the say path moves it
//! to the script thread under [D6](../../docs/DECISIONS.md), and stays
//! single-owner and not `Sync`.
//!
//! `fixtures/script-oracle/listens.txt` is written by `tools/script-oracle`
//! (P4.19c, Q259): a real Phlox engine at the pin delivered chat to listens
//! under the shipped caps. The file carries the filter chain Phlox applies -
//! channel, then distance, then name, key and message - a prim not hearing
//! itself, the 64, 1000 and 20 caps, a refused 65th listen, and a speaker
//! exactly at the range not heard. `the_listens_recording_matches_the_p4_19c_row`
//! matches the file against the row; `the_listens_recording_replays_through_ferroan_listens`
//! replays the file through [`ListenManager`] and compares every recorded
//! number. The expected values are the recording; the row itself gives the
//! filter order, the caps, the refused 65th listen and the exact-range
//! refusal.

use std::collections::{HashMap, VecDeque};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::events::{EventQueue, Posted};

use ferroan_diag::{
    Kind, SCRIPT_LISTEN_FILTER_BYTES, SCRIPT_LISTEN_PER_REGION, SCRIPT_LISTEN_PER_SCRIPT,
    SCRIPT_LISTEN_RATE, SCRIPT_LISTEN_TEXT_BYTES, drop_bound, refuse,
};
use uuid::Uuid;

/// UTF-8 bytes one registration filter argument (name or message) may hold.
/// The pin caps no argument — `Add` takes the script's strings as they are
/// (`PhloxListenManager.cs` 231–308) — so this is Ferroan's resource bound,
/// set at the outbound object-chat limit: the object-chat text a filter can
/// match is cut to `script.chat-bytes` (Phlox `CapChatBytes`,
/// `LSLSystemAPI.cs` 1532–1581), and a longer filter can never match it.
/// Region chat is a later row (Q365). The tie is compile-time:
/// `ferroan-scene`'s `OBJECT_SAY_BYTES` — the cut that reports
/// `script.chat-bytes` — asserts equality with this constant in its
/// `frame.rs`, so the two cannot drift.
pub const LISTEN_FILTER_BYTES: usize = 1024;

/// UTF-8 bytes one delivered speaker name or message may hold. The pin's
/// `PostListenEvent` copies the scene's text with no cap
/// (`PhloxListenManager.cs` 751–778); the wired source cuts object chat to
/// `script.chat-bytes` before a listener hears it, so this is the same
/// resource bound as [`LISTEN_FILTER_BYTES`], checked once before the
/// per-registration copies. The tie is compile-time: `ferroan-scene`'s
/// `OBJECT_SAY_BYTES` asserts equality with this constant in its `frame.rs`.
pub const LISTEN_TEXT_BYTES: usize = 1024;

/// `ChatTypeEnum.Whisper`: the whisper range applies.
pub const CHAT_WHISPER: u8 = 0;
/// `ChatTypeEnum.Say`: the say range applies.
pub const CHAT_SAY: u8 = 1;
/// `ChatTypeEnum.Shout`: the shout range applies.
pub const CHAT_SHOUT: u8 = 2;
/// `ChatTypeEnum.Region`: no range; every listen on the channel hears it.
pub const CHAT_REGION: u8 = 7;
/// `ChatTypeEnum.Direct` (`llRegionSayTo`): reaches no listen until the
/// wiring row (P4.F3.2, Q365) supplies the destination. Phlox delivers an
/// addressed chat to the destination prim's listens, or to the listens in
/// the destination avatar's attachments (`PhloxListenManager.cs` 540–557,
/// `DestIdMatches` 589–596); this record carries no destination to filter
/// on, and a region-wide delivery would reach listeners the chat was never
/// addressed to.
pub const CHAT_DIRECT: u8 = 9;

/// The most listens one script may hold with no
/// `[LL-Functions] max_listens_per_script`: SL's 65, and the core
/// `WorldCommModule`'s default (`m_maxhandles`). The shipped ini sets 64.
pub const DEFAULT_MAX_LISTENS_PER_SCRIPT: i64 = 65;
/// The most listens all of one region's scripts may hold with no
/// `[LL-Functions] max_listens_per_region`: `WorldCommModule`'s default
/// (`m_maxlisteners`). The shipped ini sets the same.
pub const DEFAULT_MAX_LISTENS_PER_REGION: i64 = 1000;
/// The listen events per second one script may receive with no
/// `[InWorldz.Phlox] MaxListenEventsPerSecond`. The key ships commented, so
/// 20 stands. 0 or below delivers them all.
pub const DEFAULT_MAX_LISTEN_EVENTS_PER_SECOND: i64 = 20;
/// The default `[Chat] whisper_distance`.
pub const DEFAULT_WHISPER_DISTANCE: i64 = 10;
/// The default `[Chat] say_distance`.
pub const DEFAULT_SAY_DISTANCE: i64 = 20;
/// The default `[Chat] shout_distance`.
pub const DEFAULT_SHOUT_DISTANCE: i64 = 100;

/// The caps and ranges a [`ListenManager`] carries, as `ReadListenCaps` and
/// the `[Chat]` keys give them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListenLimits {
    /// `[LL-Functions] max_listens_per_script`. Below 1 means no limit,
    /// normalised to 2,147,483,647 — the reference's signed maximum, the
    /// domain the handle lives in — and a larger value clamps to it.
    pub max_listens_per_script: i64,
    /// `[LL-Functions] max_listens_per_region`. Below 1 means no limit,
    /// normalised the same way, and a region cap below the script cap is
    /// raised to it.
    pub max_listens_per_region: i64,
    /// `[InWorldz.Phlox] MaxListenEventsPerSecond`. 0 or below delivers them
    /// all.
    pub max_listen_events_per_second: i64,
    /// `[Chat] whisper_distance`.
    pub whisper_distance: i64,
    /// `[Chat] say_distance`.
    pub say_distance: i64,
    /// `[Chat] shout_distance`.
    pub shout_distance: i64,
}

impl Default for ListenLimits {
    /// The code defaults: 65 per script, 1000 per region, 20 a second, and
    /// the `[Chat]` distances 10, 20 and 100. The shipped region overrides
    /// the script cap to 64 (`RegionServerDefaults.ini` 2184).
    fn default() -> Self {
        Self {
            max_listens_per_script: DEFAULT_MAX_LISTENS_PER_SCRIPT,
            max_listens_per_region: DEFAULT_MAX_LISTENS_PER_REGION,
            max_listen_events_per_second: DEFAULT_MAX_LISTEN_EVENTS_PER_SECOND,
            whisper_distance: DEFAULT_WHISPER_DISTANCE,
            say_distance: DEFAULT_SAY_DISTANCE,
            shout_distance: DEFAULT_SHOUT_DISTANCE,
        }
    }
}

/// One line of chat as `DeliverChat` takes it: the type, the channel, the
/// speaker and the message. `speaker_position` is where the chat says it was
/// spoken from; a ranged chat re-reads the speaker's position through the
/// resolver when the source knows the speaker.
#[derive(Debug, Clone, Copy)]
pub struct Chat<'a> {
    /// A `ChatTypeEnum` value: [`CHAT_WHISPER`], [`CHAT_SAY`], [`CHAT_SHOUT`]
    /// or [`CHAT_REGION`]. [`CHAT_DIRECT`] and every other value reach no
    /// listen: Direct waits for the destination (Q365), and the rest reach
    /// no listen as Phlox's `default: return` does.
    pub kind: u8,
    pub channel: i32,
    pub speaker_name: &'a str,
    pub speaker_key: Uuid,
    pub message: &'a str,
    pub speaker_position: [f32; 3],
}

/// One matched listen, as `PostListenEvent` builds it: the four arguments
/// the `listen` handler takes, and the script that holds the listen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListenEvent {
    /// The listening script's item.
    pub item: Uuid,
    pub channel: i32,
    /// The speaker's name.
    pub name: String,
    /// The speaker's key, as the handler's `key id` argument.
    pub key: String,
    pub message: String,
}

/// Where matched listen events go. Phlox posts each to the scheduler, which
/// queues it for the listening script under the manager's lock; a listen
/// removed before the post lands is not posted, and that check comes with
/// removal (P4.11, P4.F3.3). `listen` is not an overflow event, so it counts
/// toward the script's 64. [`ListenRouter`] implements this over the script
/// thread; P4.F3.1 (Q364) extends it over the builtins' chat.
pub trait ListenSink {
    /// Queue one matched listen for the script that holds it.
    fn post(&mut self, event: ListenEvent);
}

/// One registered listen. Mirrors the LSL `llListen()` parameters plus the
/// prim identity delivery needs; the script's item is the key of the map the
/// manager holds them in. The saved record, the regex bitfield and the
/// removed flag come with P4.13c, P4.F3.3 and P4.11.
#[derive(Debug, Clone)]
struct ListenEntry {
    handle: i32,
    host: Uuid,
    channel: i32,
    name: String,
    key: Uuid,
    msg: String,
    /// Always true until `llListenControl` (P4.F3.3) arrives; the chain
    /// checks it as Phlox's does.
    active: bool,
}

/// The region's listens: `PhloxListenManager`. One manager belongs to one
/// owner. Phlox's lock is the caller's thread discipline here: `add` and
/// `deliver_chat` run on the thread that owns the manager. The
/// [`ListenRouter`] below is the owner's unit: it is `Send` so the
/// channel-0 object say path can move it to the script thread under
/// [D6](../../docs/DECISIONS.md), and it stays single-owner and not `Sync`.
/// P4.F3.1 (Q364) extends it over the full chat builtins.
pub struct ListenManager {
    limits: ListenLimits,
    per_script: usize,
    per_region: usize,
    /// All listens, keyed by (item, handle) for the caps and the reuse rule,
    /// and by channel for delivery: a line of chat looks only at the listens
    /// on its channel instead of every listen in the region.
    by_item: HashMap<Uuid, HashMap<i32, ListenEntry>>,
    by_channel: HashMap<i32, Vec<(Uuid, i32)>>,
    /// A script's listen delivery count in the current one-second window.
    rate_tracker: HashMap<Uuid, (i64, i64)>,
    /// Every listen this manager's scripts hold in the region, active or
    /// switched off, for the per-region cap.
    listen_count: usize,
    /// Listen events the rate cap has dropped.
    dropped: u64,
    /// The wall-clock second the rate cap counts in. `Send` so the
    /// [`ListenRouter`] can carry the manager to the script thread; the
    /// closure itself stays on the one owner.
    current_second: Box<dyn Fn() -> i64 + Send>,
}

impl ListenManager {
    /// A manager with the caps and ranges given, as Phlox's constructor takes
    /// them: a cap below 1 means no limit, normalised to the reference's
    /// signed maximum 2,147,483,647 — the domain the signed handle lives in
    /// (`PhloxListenManager.cs` 169–171, 205–208) — and a region cap below
    /// the script cap is raised to it. [`ListenLimits::default`] is the code
    /// defaults; the shipped region passes 64, 1000, 20 and the 10, 20, 100
    /// ranges.
    pub fn new(limits: ListenLimits) -> Self {
        let per_script = cap(limits.max_listens_per_script);
        let per_region = cap(limits.max_listens_per_region).max(per_script);
        Self {
            limits,
            per_script: per_script as usize,
            per_region: per_region as usize,
            by_item: HashMap::new(),
            by_channel: HashMap::new(),
            rate_tracker: HashMap::new(),
            listen_count: 0,
            dropped: 0,
            current_second: Box::new(system_second),
        }
    }

    /// `Add`: register one listen and hand back its handle, the lowest
    /// integer at least 1 this script does not hold (0 is never a handle). An
    /// active listen of this script already holding the same channel, host,
    /// key and ordinal-equal name and message returns its handle; one
    /// switched off with `llListenControl` is not reused. -1 when a cap or
    /// the text bound refuses, with no script error and no shout.
    pub fn add(
        &mut self,
        item: Uuid,
        host: Uuid,
        channel: i32,
        name: &str,
        key: Uuid,
        msg: &str,
    ) -> i32 {
        // The text bound: the pin caps no filter argument, and every
        // registration compares and copies them. Ferroan bounds both before
        // either, and refuses a longer filter with -1 like a full cap; the
        // readout's observed value is the bytes that would have been stored.
        let filter_cap = u64::try_from(LISTEN_FILTER_BYTES).unwrap_or(u64::MAX);
        let name_bytes = u64::try_from(name.len()).unwrap_or(u64::MAX);
        let msg_bytes = u64::try_from(msg.len()).unwrap_or(u64::MAX);
        if name_bytes > filter_cap || msg_bytes > filter_cap {
            refuse(
                SCRIPT_LISTEN_FILTER_BYTES,
                Kind::Hard,
                filter_cap,
                name_bytes.max(msg_bytes),
                "script listen",
            );
            return -1;
        }
        // Halcyon's AddListener reuse rule: same filter settings, same handle.
        if let Some(handle) = self
            .by_item
            .get(&item)
            .and_then(|by_handle| {
                by_handle.values().find(|held| {
                    held.active
                        && held.channel == channel
                        && held.host == host
                        && held.key == key
                        && held.name == name
                        && held.msg == msg
                })
            })
            .map(|held| held.handle)
        {
            return handle;
        }
        // The per-script cap counts every listen the script holds, active or
        // switched off.
        if let Some(existing) = self.by_item.get(&item)
            && existing.len() >= self.per_script
        {
            refuse(
                SCRIPT_LISTEN_PER_SCRIPT,
                Kind::Hard,
                u64::try_from(self.per_script).unwrap_or(u64::MAX),
                u64::try_from(existing.len())
                    .unwrap_or(u64::MAX)
                    .saturating_add(1),
                "script listen",
            );
            return -1;
        }
        // WorldCommModule.Listen: `if (m_curlisteners < m_maxlisteners)`,
        // after the reuse check; -1 otherwise.
        if self.listen_count >= self.per_region {
            refuse(
                SCRIPT_LISTEN_PER_REGION,
                Kind::Hard,
                u64::try_from(self.per_region).unwrap_or(u64::MAX),
                u64::try_from(self.listen_count)
                    .unwrap_or(u64::MAX)
                    .saturating_add(1),
                "script listen",
            );
            return -1;
        }
        // Each script numbers its own listens: the lowest handle at least 1
        // it does not hold, as the core WorldCommModule's ListenerManager
        // .GetNewHandle and Halcyon's do (PhloxListenManager.cs 272–276).
        // The handle is signed, and the cap normalisation keeps an
        // unlimited cap inside that domain; a script holding every handle
        // of the domain is refused like a full cap, and the scan never
        // increments past the boundary.
        let handle = match next_free_handle(1, |candidate| {
            self.by_item
                .get(&item)
                .is_some_and(|held| held.contains_key(&candidate))
        }) {
            Some(handle) => handle,
            // Unreachable while the per-script cap normalises to i32::MAX:
            // the cap check above refuses once the script holds that many,
            // so the scan always finds a free handle below it. The
            // boundary is checked anyway, so the increment cannot leave
            // the signed domain.
            None => {
                let maximum = u64::try_from(i32::MAX).unwrap_or(u64::MAX);
                refuse(
                    SCRIPT_LISTEN_PER_SCRIPT,
                    Kind::Hard,
                    maximum,
                    maximum + 1,
                    "script listen",
                );
                return -1;
            }
        };
        self.by_item.entry(item).or_default().insert(
            handle,
            ListenEntry {
                handle,
                host,
                channel,
                name: name.to_owned(),
                key,
                msg: msg.to_owned(),
                active: true,
            },
        );
        self.by_channel
            .entry(channel)
            .or_default()
            .push((item, handle));
        self.listen_count += 1;
        handle
    }

    /// `DeliverChat`: evaluate every registered listen against one line of
    /// chat, and post the matches to their scripts through `sink`, in the
    /// channel index's order.
    ///
    /// `positions` answers where a key speaks and listens from - the prim's
    /// position, or for a worn attachment its avatar's, as `ChatPosition`
    /// does - and `None` when the source does not know the key. A key it does
    /// not know hears nothing ranged; a speaker it does know speaks from the
    /// position it answers, over the chat's own.
    pub fn deliver_chat(
        &mut self,
        chat: &Chat<'_>,
        positions: &dyn Fn(Uuid) -> Option<[f32; 3]>,
        sink: &mut dyn ListenSink,
    ) {
        let (range, ranged) = match chat.kind {
            CHAT_WHISPER => (self.limits.whisper_distance as f32, true),
            CHAT_SAY => (self.limits.say_distance as f32, true),
            CHAT_SHOUT => (self.limits.shout_distance as f32, true),
            // Region reaches the whole region: Phlox gives it an unlimited
            // range, and YEngine's squared ranges deliver it with no
            // distance test.
            CHAT_REGION => (0.0, false),
            // Direct (llRegionSayTo) reaches no listen until the wiring row
            // (P4.F3.2, Q365) supplies the destination: Phlox delivers an
            // addressed chat to the destination prim's listens, or to the
            // listens in the destination avatar's attachments
            // (`PhloxListenManager.cs` 540–557, `DestIdMatches` 589–596),
            // and this record carries no destination. Delivering it
            // region-wide would reach listeners the chat was never
            // addressed to.
            CHAT_DIRECT => return,
            // Every other ChatTypeEnum reaches no listen. The DebugChannel
            // rewrite the engine makes around a script's own chat
            // (`SpokenType`) belongs to the wiring, a later row.
            _ => return,
        };
        // The delivered-text bound: the pin's PostListenEvent copies the
        // speaker name and message as the scene holds them, with no cap
        // (751–778), and delivery makes a fresh owned copy of each for every
        // matching registration. Ferroan bounds the name and the message
        // once, before the copies, and drops a longer line with a readout
        // rather than copy it; the wired source cuts object chat to
        // `script.chat-bytes`, so a line that reaches this bound is a caller
        // past the source's cut.
        let text_cap = u64::try_from(LISTEN_TEXT_BYTES).unwrap_or(u64::MAX);
        let name_bytes = u64::try_from(chat.speaker_name.len()).unwrap_or(u64::MAX);
        let message_bytes = u64::try_from(chat.message.len()).unwrap_or(u64::MAX);
        if name_bytes > text_cap || message_bytes > text_cap {
            drop_bound(
                SCRIPT_LISTEN_TEXT_BYTES,
                Kind::Hard,
                text_cap,
                name_bytes.max(message_bytes),
                "script listen",
            );
            return;
        }
        // Where the speaker is now: the source knows the speaker, so the
        // scene's position replaces the chat's own, as DeliverChat re-reads
        // it for a ranged chat.
        let mut speaker_position = chat.speaker_position;
        if ranged && let Some(position) = positions(chat.speaker_key) {
            speaker_position = position;
        }
        let range_sq = range * range;
        // A snapshot so delivery does not hold the index, as Phlox's does.
        let candidates: Vec<(Uuid, i32)> = self
            .by_channel
            .get(&chat.channel)
            .cloned()
            .unwrap_or_default();
        for (item, handle) in candidates {
            // The chain, in the order Phlox applies it: active, channel, the
            // speaker's prim, the distance when ranged, then name, key and
            // message. The entry borrow ends before the rate check.
            let matched = self
                .by_item
                .get(&item)
                .and_then(|by_handle| by_handle.get(&handle))
                .is_some_and(|entry| {
                    entry.active
                        && entry.channel == chat.channel
                        // A prim does not hear its own chat.
                        && entry.host != chat.speaker_key
                        && (!ranged
                            || positions(entry.host).is_some_and(|host_position| {
                                // The exact range is outside it: a speaker
                                // exactly at the range is not heard.
                                distance_squared(host_position, speaker_position) < range_sq
                            }))
                        // The name filter (empty = wildcard), ordinal-exact.
                        && (entry.name.is_empty() || entry.name == chat.speaker_name)
                        // The key filter (the zero key = wildcard).
                        && (entry.key.is_nil() || entry.key == chat.speaker_key)
                        // The message filter (empty = wildcard).
                        && (entry.msg.is_empty() || entry.msg == chat.message)
                });
            if !matched {
                continue;
            }
            // Rate limit: drop if this script has received too many listens
            // this second.
            if self.is_rate_limited(item) {
                continue;
            }
            // Match — build and queue the event (PostListenEvent): the four
            // arguments the VM hands the handler.
            sink.post(ListenEvent {
                item,
                channel: chat.channel,
                name: chat.speaker_name.to_owned(),
                key: chat.speaker_key.to_string(),
                message: chat.message.to_owned(),
            });
        }
    }

    /// How many listens this manager's scripts hold in the region.
    pub fn listen_count(&self) -> usize {
        self.listen_count
    }

    /// Listen events the rate cap has dropped.
    pub fn dropped_listen_events(&self) -> u64 {
        self.dropped
    }

    /// The wall-clock second the rate cap counts in. Phlox's seam is
    /// internal, "a test sets its own"; the replay pins it so a burst meets
    /// one second however long the run takes. The default is the system
    /// clock.
    pub fn set_current_second<F>(&mut self, current_second: F)
    where
        F: Fn() -> i64 + Send + 'static,
    {
        self.current_second = Box::new(current_second);
    }

    /// `IsRateLimited`: the count for one script in the current one-second
    /// window. True when the cap refuses the event; the refusal is counted
    /// and reported.
    fn is_rate_limited(&mut self, item: Uuid) -> bool {
        let cap = self.limits.max_listen_events_per_second;
        if cap <= 0 {
            return false;
        }
        let now = (self.current_second)();
        if let Some((held, window)) = self.rate_tracker.get(&item).copied()
            && window == now
        {
            if held < cap {
                self.rate_tracker.insert(item, (held + 1, now));
                return false;
            }
            self.dropped = self.dropped.saturating_add(1);
            drop_bound(
                SCRIPT_LISTEN_RATE,
                Kind::Hard,
                u64::try_from(cap).unwrap_or(u64::MAX),
                u64::try_from(held).unwrap_or(u64::MAX).saturating_add(1),
                "script listen",
            );
            return true;
        }
        // A new second: the count starts again.
        self.rate_tracker.insert(item, (1, now));
        false
    }
}

/// The region's listen wiring: a region-owned [`ListenManager`] and the
/// per-script [`EventQueue`] a delivered listen posts to. One owner, on the
/// script thread under [D6](../../docs/DECISIONS.md): the channel-0 object
/// say path (`deliver_script_say` in `ferroan-client`) moves the router
/// there once, and the script thread delivers and takes. The queues are the
/// P4.2 ones: `listen` is not an overflow event, so it counts toward the
/// script's 64, and a drop reports through `script.event-queue`. The
/// contents wait behind the queue entries, as the pin's queue holds the
/// posted event, and a take moves them with it. P4.F3.1 (Q364) extends this
/// over the builtins' chat and the scene's positions, including the
/// worn-attachment fold.
pub struct ListenRouter {
    manager: ListenManager,
    /// The queues the delivered listens post to, per listening script item.
    queues: HashMap<Uuid, EventQueue>,
    /// The matched listens behind the queues, per item: the four arguments
    /// the `listen` handler takes, in queue order.
    pending: HashMap<Uuid, VecDeque<ListenEvent>>,
}

impl ListenRouter {
    /// A router with the caps and ranges given, as [`ListenManager::new`]
    /// takes them: the shipped region passes 64, 1000, 20 and the 10, 20,
    /// 100 ranges.
    pub fn new(limits: ListenLimits) -> Self {
        Self {
            manager: ListenManager::new(limits),
            queues: HashMap::new(),
            pending: HashMap::new(),
        }
    }

    /// The region's manager: the caps, the counts and the rate window.
    pub fn manager(&mut self) -> &mut ListenManager {
        &mut self.manager
    }

    /// Register one listen for a script, as [`ListenManager::add`] does: the
    /// handle, or -1 at a cap or over the text bound.
    pub fn add(
        &mut self,
        item: Uuid,
        host: Uuid,
        channel: i32,
        name: &str,
        key: Uuid,
        msg: &str,
    ) -> i32 {
        self.manager.add(item, host, channel, name, key, msg)
    }

    /// Deliver one line of object chat — the channel-0 say path's text —
    /// through the manager with this router as the sink. The kind is
    /// [`CHAT_SAY`]: object chat is a say, and the whisper, shout and
    /// region builtins are later rows (Q364, Q365).
    pub fn deliver_object_say(
        &mut self,
        source: Uuid,
        channel: i32,
        name: &str,
        message: &str,
        position: [f32; 3],
        positions: &dyn Fn(Uuid) -> Option<[f32; 3]>,
    ) {
        let chat = Chat {
            kind: CHAT_SAY,
            channel,
            speaker_name: name,
            speaker_key: source,
            message,
            speaker_position: position,
        };
        let mut sink = RouterSink {
            queues: &mut self.queues,
            pending: &mut self.pending,
        };
        self.manager.deliver_chat(&chat, positions, &mut sink);
    }

    /// The listening script's next queued listen, with its four arguments,
    /// or `None` when its queue is empty. A take moves the contents with
    /// the queue entry, as a queue pop frees the slot.
    pub fn take(&mut self, item: Uuid) -> Option<ListenEvent> {
        let queue = self.queues.get_mut(&item)?;
        queue.pop()?;
        self.pending.get_mut(&item)?.pop_front()
    }

    /// How many events the script's queue holds.
    pub fn queue_len(&self, item: Uuid) -> usize {
        self.queues.get(&item).map_or(0, EventQueue::len)
    }
}

/// The router's sink: the queues and the pending contents, borrowed apart
/// so `deliver_object_say` can hold the manager and the sink at once.
struct RouterSink<'a> {
    queues: &'a mut HashMap<Uuid, EventQueue>,
    pending: &'a mut HashMap<Uuid, VecDeque<ListenEvent>>,
}

impl ListenSink for RouterSink<'_> {
    fn post(&mut self, event: ListenEvent) {
        // `listen` is not an overflow event: it counts toward the
        // script's 64, and the queue reports a drop. The contents wait
        // with the queue entry only when it queued.
        let queue = self.queues.entry(event.item).or_default();
        if queue.push(Posted::Ordinary) {
            self.pending.entry(event.item).or_default().push_back(event);
        }
    }
}

/// A cap as the constructor normalises it: below 1 means no limit, the
/// reference's signed maximum (`PhloxListenManager.cs` 169–171 and
/// 205–208), and a larger positive value clamps to the same maximum —
/// the handle a registration gets is signed, and the reference's config
/// reader cannot represent a cap beyond it.
fn cap(value: i64) -> i32 {
    if value < 1 {
        i32::MAX
    } else {
        i32::try_from(value).unwrap_or(i32::MAX)
    }
}

/// The lowest handle at least 1 a script does not hold, or `None` when
/// every handle of the signed domain is held: the increment would leave
/// the domain the cap normalisation keeps registration in. The pin's scan
/// (`PhloxListenManager.cs` 272–276) cannot reach that point, because the
/// cap it checks first is the same domain; Ferroan checks the boundary
/// itself instead of trusting the order.
fn next_free_handle(mut handle: i32, held: impl Fn(i32) -> bool) -> Option<i32> {
    while held(handle) {
        handle = handle.checked_add(1)?;
    }
    Some(handle)
}

/// `Vector3.DistanceSquared`, in the same float arithmetic.
fn distance_squared(a: [f32; 3], b: [f32; 3]) -> f32 {
    let (dx, dy, dz) = (a[0] - b[0], a[1] - b[1], a[2] - b[2]);
    dx * dx + dy * dy + dz * dz
}

/// The system clock's second, the rate cap's default window.
fn system_second() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use crate::events::{EventQueue, Posted};

    use super::*;

    fn sha256(bytes: &[u8]) -> String {
        use sha2::{Digest, Sha256};
        Sha256::digest(bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }

    fn unhex(text: &str) -> String {
        let bytes: Vec<u8> = text
            .as_bytes()
            .chunks(2)
            .map(|pair| {
                let digit = |c: u8| match c {
                    b'0'..=b'9' => c - b'0',
                    b'a'..=b'f' => c - b'a' + 10,
                    _ => panic!("not hex: {}", String::from_utf8_lossy(pair)),
                };
                (digit(pair[0]) << 4) | digit(pair[1])
            })
            .collect();
        String::from_utf8(bytes).expect("the recording's hex is UTF-8")
    }

    /// A position triple as the recording writes it (`12.5 40 23`).
    fn position(words: &[&str]) -> [f64; 3] {
        let mut parts = words.iter();
        let mut value = || {
            parts
                .next()
                .and_then(|word| word.parse::<f64>().ok())
                .unwrap_or_else(|| panic!("not a position: {words:?}"))
        };
        [value(), value(), value()]
    }

    fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
        let (dx, dy, dz) = (a[0] - b[0], a[1] - b[1], a[2] - b[2]);
        (dx * dx + dy * dy + dz * dz).sqrt()
    }

    /// One participant the run places: the listener, a speaker, the rate
    /// listener or the burst prim.
    struct Placed {
        name: String,
        id: Uuid,
        at: [f64; 3],
    }

    impl Placed {
        /// The position as the manager measures with: the run places its
        /// prims at values `f32` holds exactly.
        fn position(&self) -> [f32; 3] {
            [self.at[0] as f32, self.at[1] as f32, self.at[2] as f32]
        }
    }

    /// One chat line: the speaker, the channel and the message, as the scene
    /// carried it.
    struct ChatLine {
        speaker: String,
        channel: i32,
        message: String,
    }

    /// One listen line: what Phlox posted to the listener, the four arguments
    /// the VM hands the handler.
    #[derive(PartialEq, Debug)]
    struct Heard {
        channel: i32,
        name: String,
        key: String,
        message: String,
    }

    /// `fixtures/script-oracle/listens.txt`, parsed once for both tests.
    struct Recording {
        engine: String,
        script_hash: String,
        caps: (i64, i64, i64),
        /// The rate window the harness pinned the manager's seam to. The
        /// recording carries the value, so the replay reads it from the
        /// capture instead of choosing its own.
        rate_window: i64,
        ranges: (i64, i64, i64),
        listener: Placed,
        speakers: Vec<Placed>,
        ratee: Placed,
        burst: Placed,
        chats: Vec<ChatLine>,
        heard: Vec<Heard>,
        rate: (i64, i64, i64),
        fills: Vec<(i64, i64, i64)>,
        listens: String,
        queue: String,
        // The YEngine listener observation (the review's FIX 5): an actual YEngine
        // listener registered through the core WorldComm module heard the
        // just-inside say and missed the say at exactly the range.
        yscript_hash: String,
        ylistener: Placed,
        y_speakers: Vec<Placed>,
        y_chats: Vec<ChatLine>,
        y_heard: Vec<Heard>,
    }

    impl Recording {
        /// A speaker or the listener by name.
        fn participant(&self, name: &str) -> &Placed {
            if self.listener.name == name {
                return &self.listener;
            }
            self.speakers
                .iter()
                .find(|speaker| speaker.name == name)
                .unwrap_or_else(|| panic!("the recording has no {name}"))
        }
    }

    fn parse(text: &str) -> Recording {
        let mut engine = None;
        let mut script_hash = None;
        let mut caps = None;
        let mut rate_window = None;
        let mut ranges = None;
        let mut listener = None;
        let mut speakers: Vec<Placed> = Vec::new();
        let mut ratee = None;
        let mut burst = None;
        let mut chats: Vec<ChatLine> = Vec::new();
        let mut heard: Vec<Heard> = Vec::new();
        let mut rate = None;
        let mut fills: Vec<(i64, i64, i64)> = Vec::new();
        let mut listens = None;
        let mut queue = None;
        // The YEngine listener observation (the review's FIX 5).
        let mut yscript_hash = None;
        let mut ylistener = None;
        let mut y_speakers: Vec<Placed> = Vec::new();
        let mut y_chats: Vec<ChatLine> = Vec::new();
        let mut y_heard: Vec<Heard> = Vec::new();
        for line in text.lines() {
            let words: Vec<&str> = line.split(' ').collect();
            match words.as_slice() {
                ["pin", _] => {}
                ["engine", name] => engine = Some((*name).to_owned()),
                ["script", hash] => script_hash = Some((*hash).to_owned()),
                [
                    "caps",
                    "per-script",
                    per_script,
                    "per-region",
                    per_region,
                    "rate",
                    rate_cap,
                ] => {
                    caps = Some((
                        per_script.parse().unwrap(),
                        per_region.parse().unwrap(),
                        rate_cap.parse().unwrap(),
                    ));
                }
                ["rate-window", window] => rate_window = Some(window.parse().unwrap()),
                ["ranges", "whisper", whisper, "say", say, "shout", shout] => {
                    ranges = Some((
                        whisper.parse().unwrap(),
                        say.parse().unwrap(),
                        shout.parse().unwrap(),
                    ));
                }
                ["listener", name, id, "owner", _owner, "at", ..] => {
                    listener = Some(Placed {
                        name: (*name).to_owned(),
                        id: id.parse().unwrap(),
                        at: position(&words[6..]),
                    });
                }
                ["speaker", name, id, "at", ..] => speakers.push(Placed {
                    name: (*name).to_owned(),
                    id: id.parse().unwrap(),
                    at: position(&words[4..]),
                }),
                // The rate run's own prims; the rate line carries the result.
                ["ratee", name, id, "at", ..] => {
                    ratee = Some(Placed {
                        name: (*name).to_owned(),
                        id: id.parse().unwrap(),
                        at: position(&words[4..]),
                    })
                }
                ["burst", name, id, "at", ..] => {
                    burst = Some(Placed {
                        name: (*name).to_owned(),
                        id: id.parse().unwrap(),
                        at: position(&words[4..]),
                    })
                }
                ["chat", speaker, channel, hex] => chats.push(ChatLine {
                    speaker: (*speaker).to_owned(),
                    channel: channel.parse().unwrap(),
                    message: unhex(hex),
                }),
                ["listen", channel, name, key, hex] => heard.push(Heard {
                    channel: channel.parse().unwrap(),
                    name: (*name).to_owned(),
                    key: (*key).to_owned(),
                    message: unhex(hex),
                }),
                ["rate", sent, delivered, refused] => {
                    rate = Some((
                        sent.parse().unwrap(),
                        delivered.parse().unwrap(),
                        refused.parse().unwrap(),
                    ));
                }
                ["fill", script, accepted, refused] => fills.push((
                    script.parse().unwrap(),
                    accepted.parse().unwrap(),
                    refused.parse().unwrap(),
                )),
                ["listens", total] => listens = Some((*total).to_owned()),
                ["queue", left] => queue = Some((*left).to_owned()),
                // The YEngine listener observation (the review's FIX 5).
                ["yscript", hash] => yscript_hash = Some((*hash).to_owned()),
                ["ylistener", name, id, "owner", _owner, "at", ..] => {
                    ylistener = Some(Placed {
                        name: (*name).to_owned(),
                        id: id.parse().unwrap(),
                        at: position(&words[6..]),
                    });
                }
                ["yspeaker", name, id, "at", ..] => y_speakers.push(Placed {
                    name: (*name).to_owned(),
                    id: id.parse().unwrap(),
                    at: position(&words[4..]),
                }),
                ["ychat", speaker, channel, hex] => y_chats.push(ChatLine {
                    speaker: (*speaker).to_owned(),
                    channel: channel.parse().unwrap(),
                    message: unhex(hex),
                }),
                ["yheard", channel, name, key, hex] => y_heard.push(Heard {
                    channel: channel.parse().unwrap(),
                    name: (*name).to_owned(),
                    key: (*key).to_owned(),
                    message: unhex(hex),
                }),
                _ => panic!("unknown line in listens.txt: {line}"),
            }
        }
        Recording {
            engine: engine.expect("the recording has no engine"),
            script_hash: script_hash.expect("the recording has no script hash"),
            caps: caps.expect("the recording has no caps"),
            rate_window: rate_window.expect("the recording has no rate window"),
            ranges: ranges.expect("the recording has no ranges"),
            listener: listener.expect("the recording has no listener"),
            speakers,
            ratee: ratee.expect("the recording has no rate listener"),
            burst: burst.expect("the recording has no burst prim"),
            chats,
            heard,
            rate: rate.expect("the recording has no rate result"),
            fills,
            listens: listens.expect("the recording has no listen count"),
            queue: queue.expect("the recording has no queue result"),
            // The YEngine listener observation (the review's FIX 5).
            yscript_hash: yscript_hash.expect("the recording has no YEngine script hash"),
            ylistener: ylistener.expect("the recording has no YEngine listener"),
            y_speakers,
            y_chats,
            y_heard,
        }
    }

    /// The digest and the script hash that tie a test's file to the run the
    /// recording carries.
    fn recorded_run(listens: &str) -> Recording {
        let defaults = include_str!("../../../fixtures/script-oracle/default.txt");
        let flood = include_str!("../../../fixtures/script-oracle/flood.txt");
        let detect = include_str!("../../../fixtures/script-oracle/detect.txt");
        let digest = include_str!("../../../fixtures/script-oracle/digest.txt");
        let script = include_str!("../../../fixtures/script-oracle/listens.lsl");
        let yscript = include_str!("../../../fixtures/script-oracle/ylistens.lsl");
        assert_eq!(
            sha256(format!("{defaults}{flood}{detect}{listens}").as_bytes()),
            digest.trim()
        );
        let rec = parse(listens);
        assert_eq!(rec.script_hash, sha256(script.as_bytes()));
        assert_eq!(rec.yscript_hash, sha256(yscript.as_bytes()));
        rec
    }

    /// P4.19c's listens recording against the row: what Phlox delivered under
    /// the shipped caps, and the numbers the row names. The expected numbers
    /// are the recording; the row itself gives the filter order, the caps,
    /// the refused 65th listen and the exact-range refusal.
    #[test]
    fn the_listens_recording_matches_the_p4_19c_row() {
        let text = include_str!("../../../fixtures/script-oracle/listens.txt");
        let rec = recorded_run(text);
        let script = include_str!("../../../fixtures/script-oracle/listens.lsl");

        // The run is the pin's Phlox on the listener script.
        assert_eq!(rec.engine, "InWorldz.Phlox");

        // The caps the row names: 64 per script, 1000 per region, 20 a second.
        assert_eq!(rec.caps, (64, 1000, 20));
        // The ranges are the shipped defaults, so the say range the exact-range
        // case turns on is 20 m.
        assert_eq!(rec.ranges, (10, 20, 100));

        assert_eq!(rec.listener.name, "Listener");
        let listener_at = rec.listener.at;
        let named = rec.participant("Named");
        let inside = rec.participant("Inside");
        let edge = rec.participant("Edge");
        // The Other speaker needs no binding: its refusals are checked against
        // the chat lines by name below.

        // The script registers the four listens the chain turns on: the plain
        // channel, the name, the key and the message filters, with the Named
        // speaker's key as the key filter's literal.
        assert!(
            script.contains("llListen(11, \"\", NULL_KEY, \"\");"),
            "the script does not register the plain listen"
        );
        assert!(
            script.contains("llListen(12, \"Named\", NULL_KEY, \"\");"),
            "the script does not register the name filter"
        );
        assert!(
            script.contains(&format!(
                "llListen(13, \"\", \"{id}\", \"\");",
                id = named.id
            )),
            "the script does not register the key filter on the Named speaker"
        );
        assert!(
            script.contains("llListen(14, \"\", NULL_KEY, \"exact words\");"),
            "the script does not register the message filter"
        );

        // The filter chain, in the order Phlox applies it: channel, then
        // distance, then name, key and message. The five heard lines are
        // exactly the lines the filters let through, in delivery order.
        assert_eq!(
            rec.heard,
            vec![
                Heard {
                    channel: 11,
                    name: "Named".to_owned(),
                    key: named.id.to_string(),
                    message: "hello there".to_owned(),
                },
                Heard {
                    channel: 12,
                    name: "Named".to_owned(),
                    key: named.id.to_string(),
                    message: "hi".to_owned(),
                },
                Heard {
                    channel: 13,
                    name: "Named".to_owned(),
                    key: named.id.to_string(),
                    message: "keyed".to_owned(),
                },
                Heard {
                    channel: 14,
                    name: "Named".to_owned(),
                    key: named.id.to_string(),
                    message: "exact words".to_owned(),
                },
                Heard {
                    channel: 11,
                    name: "Inside".to_owned(),
                    key: inside.id.to_string(),
                    message: "nearby".to_owned(),
                },
            ],
            "the listener heard more or fewer than the five the filters let"
        );

        // Every heard line is a chat the scene carried, from the speaker whose
        // key the line holds.
        for line in &rec.heard {
            assert!(
                rec.chats.iter().any(|chat| chat.speaker == line.name
                    && chat.channel == line.channel
                    && chat.message == line.message),
                "the listener heard {} {:?} which the scene never carried",
                line.channel,
                line.message
            );
        }

        // The refusals, one per filter and the self case: each is a chat the
        // scene carried and the listener did not get.
        let refused = |speaker: &str, channel: i32, message: &str| {
            assert!(
                rec.chats.iter().any(|chat| chat.speaker == speaker
                    && chat.channel == channel
                    && chat.message == message),
                "the scene never carried {speaker}'s {message:?} on {channel}"
            );
            assert!(
                !rec.heard.iter().any(|line| line.channel == channel
                    && line.message == message
                    && line.name == speaker),
                "{speaker}'s {message:?} on {channel} was heard although the row refuses it"
            );
        };
        // A prim does not hear itself: the listener's own say on its own channel.
        refused("Listener", 11, "myself");
        // Channel: the listener holds no listen on 21.
        refused("Named", 21, "wrong channel");
        // Name: channel 12 answers only the name the filter holds.
        refused("Other", 12, "hi");
        // Key: channel 13 answers only the key the filter holds.
        refused("Other", 13, "keyed");
        // Message: channel 14 answers only the exact message.
        refused("Named", 14, "almost exact");

        // Distance: the speaker exactly at the say range is not heard, and the
        // speaker just inside it is. The positions are the recording's, and
        // the range is the recording's say range.
        let say_range = rec.ranges.1 as f64;
        assert_eq!(
            distance(edge.at, listener_at),
            say_range,
            "the Edge speaker is not exactly at the range"
        );
        refused("Edge", 11, "at the edge");
        assert!(
            distance(inside.at, listener_at) < say_range,
            "the Inside speaker is not inside the range"
        );

        // The YEngine observation: an actual YEngine listener, registered through
        // the core WorldComm module, heard the just-inside say and missed the say
        // at exactly the range - the delivery predicate WorldCommModule.TryEnqueueMessage
        // applies (WorldCommModule.cs 687-743, the strict test at 737). Both
        // engines agree a speaker exactly at the range is not heard, as the row
        // requires.
        assert_eq!(rec.ylistener.name, "YListener");
        let yinside = rec
            .y_speakers
            .iter()
            .find(|speaker| speaker.name == "YInside")
            .expect("the recording has no YInside speaker");
        let yedge = rec
            .y_speakers
            .iter()
            .find(|speaker| speaker.name == "YEdge")
            .expect("the recording has no YEdge speaker");
        // The script registers the one open listen on the YEngine channel.
        let yscript = include_str!("../../../fixtures/script-oracle/ylistens.lsl");
        assert!(
            yscript.contains("llListen(41, \"\", NULL_KEY, \"\");"),
            "the YEngine script does not register the plain listen"
        );
        // The geometry is the Phlox run's: YInside just inside, YEdge exactly at
        // the say range, from the YEngine listener.
        assert_eq!(
            distance(yedge.at, rec.ylistener.at),
            say_range,
            "the YEdge speaker is not exactly at the range"
        );
        assert!(
            distance(yinside.at, rec.ylistener.at) < say_range,
            "the YInside speaker is not inside the range"
        );
        // The scene carried both says.
        assert!(
            rec.y_chats.iter().any(|chat| chat.speaker == "YInside"
                && chat.channel == 41
                && chat.message == "just inside"),
            "the scene never carried the YInside say"
        );
        assert!(
            rec.y_chats.iter().any(|chat| chat.speaker == "YEdge"
                && chat.channel == 41
                && chat.message == "at the edge"),
            "the scene never carried the YEdge say"
        );
        // The listener heard exactly the inside say, with the four arguments, and
        // missed the say at exactly the range.
        assert_eq!(
            rec.y_heard.len(),
            1,
            "the YEngine listener heard more or fewer than the one say"
        );
        let yheard = &rec.y_heard[0];
        assert_eq!(yheard.channel, 41);
        assert_eq!(yheard.name, "YInside");
        assert_eq!(yheard.key, yinside.id.to_string());
        assert_eq!(yheard.message, "just inside");
        assert!(
            rec.y_chats.iter().any(|chat| chat.speaker == yheard.name
                && chat.channel == yheard.channel
                && chat.message == yheard.message),
            "the YEngine listener heard a say the scene never carried"
        );
        assert!(
            !rec.y_heard.iter().any(|line| line.name == "YEdge"),
            "the YEngine listener heard the say at exactly the range"
        );

        // The rate cap: the burst of 25 meets one window, 20 are delivered and
        // the rest refused.
        assert_eq!(rec.rate, (25, 20, 5));
        assert_eq!(
            rec.rate.1, rec.caps.2,
            "the delivered count is not the rate cap"
        );

        // The per-script cap: every fill script takes its 64 and is refused
        // the 65th; the 16th meets the region cap first and the region stands
        // at 1000.
        assert_eq!(rec.fills.len(), 16, "the recording fills neither cap");
        for (index, fill) in rec.fills.iter().enumerate() {
            let (script, accepted, refused) = *fill;
            assert_eq!(script, index as i64 + 1);
            assert_eq!(
                accepted + refused,
                65,
                "fill {script} did not try 65 listens"
            );
            if script < 16 {
                assert_eq!(
                    (accepted, refused),
                    (64, 1),
                    "fill {script} was not refused the 65th listen"
                );
            } else {
                assert_eq!(
                    (accepted, refused),
                    (40, 25),
                    "fill {script} did not meet the region cap at 1000"
                );
            }
        }
        assert_eq!(rec.listens, "1000", "the region does not stand at 1000");

        // The listener's queue is empty at the end of the run.
        assert_eq!(rec.queue, "0");
    }

    /// The replay's sink: every event Phlox would post goes into the
    /// listening script's queue, as `listen` counts toward the script's 64,
    /// and is recorded for the comparison.
    struct ReplaySink {
        queues: HashMap<Uuid, EventQueue>,
        delivered: Vec<ListenEvent>,
    }

    impl ReplaySink {
        fn new() -> Self {
            Self {
                queues: HashMap::new(),
                delivered: Vec::new(),
            }
        }
    }

    impl ListenSink for ReplaySink {
        fn post(&mut self, event: ListenEvent) {
            let queue = self.queues.entry(event.item).or_default();
            // A drop here would mean the script never ran the event; the run
            // below compares every recorded number.
            assert!(
                queue.push(Posted::Ordinary),
                "the queue dropped a listen event"
            );
            self.delivered.push(event);
        }
    }

    /// The script runs its queued events: pop them all, as the scheduler runs
    /// a queued event when the script is runnable.
    fn drain(queue: &mut EventQueue) -> usize {
        let mut ran = 0;
        while queue.pop().is_some() {
            ran += 1;
        }
        ran
    }

    /// P4.7's pass: the P4.19c recording replayed through Ferroan's listen
    /// manager. Every number compared is the recording's. The manager carries
    /// the recorded caps and ranges; the recorded chats go through
    /// `deliver_chat` in the order the scene carried them, and the five heard
    /// lines come back exactly, in delivery order, which is also every
    /// refusal: the self case, the wrong channel, the name, key and message
    /// filters and the speaker exactly at the say range each leave no event.
    /// The listener runs its five listens and its queue holds what the
    /// recording's last line carries. The rate burst meets the window the
    /// recording carries — the value the harness pinned the manager's seam
    /// to — so the replay reads the window from the capture instead of a
    /// test-local constant, and the recorded delivered and refused counts
    /// come back from the manager. The region cap runs on a manager of its
    /// own, as the recording's second harness does: sixteen scripts of 65
    /// listens, each script's accepted and refused counts the recording
    /// carries, and the region standing at the recorded total.
    #[test]
    fn the_listens_recording_replays_through_ferroan_listens() {
        let text = include_str!("../../../fixtures/script-oracle/listens.txt");
        let rec = recorded_run(text);

        // The manager carries the recorded caps and ranges.
        let limits = ListenLimits {
            max_listens_per_script: rec.caps.0,
            max_listens_per_region: rec.caps.1,
            max_listen_events_per_second: rec.caps.2,
            whisper_distance: rec.ranges.0,
            say_distance: rec.ranges.1,
            shout_distance: rec.ranges.2,
        };
        let mut manager = ListenManager::new(limits);
        // The rate window the recording carries — the value the harness
        // pinned the manager's seam to — so the burst meets one second
        // however long the run takes. One window serves the whole replay.
        let rate_window = rec.rate_window;
        manager.set_current_second(move || rate_window);

        // The positions the run places, from the recording. The resolver
        // answers the prim's own position; the worn-attachment fold is the
        // scene's, and the wiring row supplies it.
        let mut places: HashMap<Uuid, [f32; 3]> = HashMap::new();
        places.insert(rec.listener.id, rec.listener.position());
        for speaker in &rec.speakers {
            places.insert(speaker.id, speaker.position());
        }
        places.insert(rec.ratee.id, rec.ratee.position());
        places.insert(rec.burst.id, rec.burst.position());
        let positions = |key: Uuid| places.get(&key).copied();

        // The queues and the deliveries, as the scheduler holds them.
        let mut sink = ReplaySink::new();

        // The run's own scripts. The recording places prims, not the items
        // their scripts hold.
        let listener_item = Uuid::from_u128(0x100);
        let ratee_item = Uuid::from_u128(0x101);

        // The listener's four listens, the registrations the recording's
        // script source carries; the recording-side test above ties the
        // script hash to those calls.
        let named = rec.participant("Named");
        for (channel, name, key, msg) in [
            (11, "", Uuid::nil(), ""),
            (12, "Named", Uuid::nil(), ""),
            (13, "", named.id, ""),
            (14, "", Uuid::nil(), "exact words"),
        ] {
            assert!(
                manager.add(listener_item, rec.listener.id, channel, name, key, msg) > 0,
                "the listener's own listen on {channel} was refused"
            );
        }
        assert_eq!(
            manager.listen_count(),
            4,
            "the listener does not hold the four listens"
        );

        // The recorded chats, in the order the scene carried them, each a
        // say from the recorded speaker at the recorded position.
        for chat in &rec.chats {
            let speaker = rec.participant(&chat.speaker);
            manager.deliver_chat(
                &Chat {
                    kind: CHAT_SAY,
                    channel: chat.channel,
                    speaker_name: &chat.speaker,
                    speaker_key: speaker.id,
                    message: &chat.message,
                    speaker_position: speaker.position(),
                },
                &positions,
                &mut sink,
            );
        }

        // The five heard lines, exactly, in delivery order, all to the
        // listener. Every refusal is a recorded chat that left no event here.
        assert_eq!(
            sink.delivered.len(),
            rec.heard.len(),
            "the manager delivered more or fewer than the recording heard"
        );
        for (event, heard) in sink.delivered.iter().zip(&rec.heard) {
            assert_eq!(event.item, listener_item);
            assert_eq!(event.channel, heard.channel);
            assert_eq!(event.name, heard.name);
            assert_eq!(event.key, heard.key);
            assert_eq!(event.message, heard.message);
        }

        // The listener runs the listens it heard; its queue is what the
        // recording's last line carries at the end of the run.
        let listener_queue = sink
            .queues
            .get_mut(&listener_item)
            .expect("the listener queued nothing");
        assert_eq!(
            drain(listener_queue),
            rec.heard.len(),
            "the listener did not run the listens it heard"
        );

        // The rate run, on the same manager: the second listener on the
        // channel the harness's rate script registers, and the burst of the
        // recorded number of says from 5 m away. The burst's message text is
        // the harness's; the filters are wildcards, so the recording does not
        // carry it.
        assert!(
            manager.add(ratee_item, rec.ratee.id, 31, "", Uuid::nil(), "") > 0,
            "the rate listener's own listen was refused"
        );
        assert_eq!(manager.listen_count(), 5);
        let heard_before = sink.delivered.len();
        for index in 1..=rec.rate.0 {
            manager.deliver_chat(
                &Chat {
                    kind: CHAT_SAY,
                    channel: 31,
                    speaker_name: &rec.burst.name,
                    speaker_key: rec.burst.id,
                    message: &format!("burst {index}"),
                    speaker_position: rec.burst.position(),
                },
                &positions,
                &mut sink,
            );
        }
        assert_eq!(
            sink.delivered.len() - heard_before,
            rec.rate.1 as usize,
            "the burst did not fill the rate window"
        );
        assert_eq!(
            manager.dropped_listen_events(),
            rec.rate.2 as u64,
            "the burst's says are not the recorded delivered and refused counts"
        );
        // A fixed window: the refused says stay refused. The rate listener
        // runs its delivered listens and its queue is left empty.
        assert_eq!(sink.delivered.len(), heard_before + rec.rate.1 as usize);
        let ratee_queue = sink
            .queues
            .get_mut(&ratee_item)
            .expect("the rate listener queued nothing");
        assert_eq!(drain(ratee_queue), rec.rate.1 as usize);
        assert!(ratee_queue.is_empty());
        assert_eq!(
            manager.dropped_listen_events(),
            rec.rate.2 as u64,
            "the fixed window delivered more than the cap allows"
        );

        // The recording's queue line: the listener's queue at the end.
        assert_eq!(
            sink.queues.get(&listener_item).map_or(0, EventQueue::len),
            rec.queue.parse::<usize>().unwrap(),
            "the listener's queue is not what the recording left"
        );

        // The region cap, on a manager of its own, as the recording's second
        // harness does: the region already holding nothing. Each fill script
        // makes the recorded number of 65 `llListen` calls on the channels
        // the harness's fill script uses, and reports what the recording
        // carries back.
        let mut filled = ListenManager::new(limits);
        assert_eq!(filled.listen_count(), 0);
        assert_eq!(rec.fills.len(), 16);
        for (index, fill) in rec.fills.iter().enumerate() {
            let script = index as i64 + 1;
            assert_eq!(fill.0, script);
            let item = Uuid::from_u128(0x200 + script as u128);
            let host = Uuid::from_u128(0x300 + script as u128);
            let mut accepted = 0;
            let mut refused = 0;
            for call in 1..=65 {
                if filled.add(item, host, 2000 + call, "", Uuid::nil(), "") > 0 {
                    accepted += 1;
                } else {
                    refused += 1;
                }
            }
            assert_eq!(
                accepted + refused,
                65,
                "fill {script} did not try 65 listens"
            );
            assert_eq!(
                (accepted as i64, refused as i64),
                (fill.1, fill.2),
                "fill {script} does not match the recording"
            );
        }
        assert_eq!(
            filled.listen_count(),
            rec.listens.parse::<usize>().unwrap(),
            "the region does not stand at the recorded count"
        );
    }

    /// The cap normalisation: below 1 means no limit, the reference's signed
    /// maximum (`PhloxListenManager.cs` 169–171 and 205–208), which is also
    /// the domain the signed handle lives in; a cap the reference's reader
    /// cannot represent clamps to the same maximum.
    #[test]
    fn the_unlimited_cap_normalises_to_the_signed_maximum() {
        assert_eq!(cap(0), i32::MAX);
        assert_eq!(cap(-1), i32::MAX);
        assert_eq!(cap(i64::MIN), i32::MAX);
        assert_eq!(cap(1), 1);
        assert_eq!(cap(64), 64);
        assert_eq!(cap(i64::from(i32::MAX) + 1), i32::MAX);
        assert_eq!(cap(i64::MAX), i32::MAX);
    }

    /// The handle scan's boundary, checked without allocating registrations:
    /// a predicate that answers "held" for every handle stops at the domain
    /// boundary instead of incrementing past it, the last handle of the
    /// domain is still handed out, and a hole below the boundary is found.
    #[test]
    fn the_handle_scan_stops_at_the_domain_boundary() {
        assert_eq!(next_free_handle(1, |_| true), None);
        assert_eq!(
            next_free_handle(i32::MAX - 1, |candidate| candidate < i32::MAX),
            Some(i32::MAX)
        );
        assert_eq!(next_free_handle(1, |candidate| candidate != 3), Some(3));
    }

    /// An addressed chat (`llRegionSayTo`) reaches no listen until the
    /// destination arrives with Q365: Phlox delivers an addressed chat only
    /// to the destination prim's listens, or to the listens in the
    /// destination avatar's attachments (`PhloxListenManager.cs` 540–557,
    /// `DestIdMatches` 589–596), and this record carries no destination;
    /// delivering it region-wide would reach listeners it was never
    /// addressed to. Region chat still reaches the whole region.
    #[test]
    fn an_addressed_chat_reaches_no_listen_until_the_destination_arrives() {
        let mut manager = ListenManager::new(ListenLimits::default());
        let item = Uuid::from_u128(0x400);
        let host = Uuid::from_u128(0x500);
        let speaker = Uuid::from_u128(0x600);
        assert!(manager.add(item, host, 5, "", Uuid::nil(), "") > 0);
        let mut sink = ReplaySink::new();
        let chat = |kind| Chat {
            kind,
            channel: 5,
            speaker_name: "Named",
            speaker_key: speaker,
            message: "addressed",
            speaker_position: [0.0, 0.0, 0.0],
        };
        manager.deliver_chat(&chat(CHAT_DIRECT), &|_| None, &mut sink);
        assert!(
            sink.delivered.is_empty(),
            "an addressed chat reached a listen without its destination"
        );
        manager.deliver_chat(&chat(CHAT_REGION), &|_| None, &mut sink);
        assert_eq!(sink.delivered.len(), 1, "region chat reached no listen");
    }

    /// The registration text bound: the pin caps no filter argument, and
    /// Ferroan refuses a longer one with -1 like a full cap, before the
    /// comparison and the copy, and reports it. A filter at the bound still
    /// registers.
    #[test]
    fn an_oversized_filter_is_refused_before_the_copy() {
        let mut manager = ListenManager::new(ListenLimits::default());
        let item = Uuid::from_u128(0x700);
        let host = Uuid::from_u128(0x800);
        let long = "a".repeat(LISTEN_FILTER_BYTES + 1);
        assert_eq!(manager.add(item, host, 1, &long, Uuid::nil(), ""), -1);
        assert_eq!(manager.add(item, host, 1, "", Uuid::nil(), &long), -1);
        assert_eq!(manager.listen_count(), 0, "a refused filter registered");
        let at_cap = "a".repeat(LISTEN_FILTER_BYTES);
        assert!(
            manager.add(item, host, 1, &at_cap, Uuid::nil(), "") > 0,
            "a filter at the bound was refused"
        );
        assert!(
            ferroan_diag::metrics().lines().any(|line| line
                .starts_with(r#"ferroan_limit_hits_total{limit="script.listen-filter-bytes""#)),
            "the refusal left no readout"
        );
    }

    /// The delivered-text bound: the name and the message are checked once,
    /// before the per-registration copies, and a longer line is dropped with
    /// a readout. A name or a message at the bound still delivers.
    #[test]
    fn an_oversized_delivered_line_is_dropped_before_the_copy() {
        let mut manager = ListenManager::new(ListenLimits::default());
        let item = Uuid::from_u128(0x900);
        let host = Uuid::from_u128(0xa00);
        let speaker = Uuid::from_u128(0xb00);
        assert!(manager.add(item, host, 1, "", Uuid::nil(), "") > 0);
        let places = |key: Uuid| {
            if key == host {
                Some([0.0_f32; 3])
            } else {
                None
            }
        };
        let mut sink = ReplaySink::new();
        fn chat<'a>(name: &'a str, message: &'a str, speaker: Uuid) -> Chat<'a> {
            Chat {
                kind: CHAT_SAY,
                channel: 1,
                speaker_name: name,
                speaker_key: speaker,
                message,
                speaker_position: [0.0, 0.0, 0.0],
            }
        }
        let long = "a".repeat(LISTEN_TEXT_BYTES + 1);
        manager.deliver_chat(&chat("Named", &long, speaker), &places, &mut sink);
        manager.deliver_chat(&chat(&long, "hello", speaker), &places, &mut sink);
        assert!(sink.delivered.is_empty(), "an oversized line was delivered");
        let at_cap = "a".repeat(LISTEN_TEXT_BYTES);
        manager.deliver_chat(&chat("Named", &at_cap, speaker), &places, &mut sink);
        assert_eq!(sink.delivered.len(), 1, "a line at the bound was dropped");
        assert!(
            ferroan_diag::metrics().lines().any(|line| line
                .starts_with(r#"ferroan_limit_hits_total{limit="script.listen-text-bytes""#)),
            "the drop left no readout"
        );
    }
}
