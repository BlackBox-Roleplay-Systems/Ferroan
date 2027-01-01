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
//   Source/OpenSim.Region.CoreModules/World/Estate/EstateManagementModule.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The estate write queue: the whole row the frame thread admits, and the
//! bound on how many may be waiting (Q723).
//!
//! The pin's `StoreEstateSettings` has more call sites than this row closes:
//! the module's `SetEstateOwner` (346, store 363), `SetEstateName` (382, store
//! 408) and `CreateEstate` (460, store 483), none of which Ferroan implements;
//! the experience delta worker `execExpDeltaRequests` (1312, store 1339), which
//! is Q720's; and the remote-admin plugin, the OAR walk and the script API.
//! The three this row closes are `Scene.EstateDataService.StoreEstateSettings`
//! at `EstateManagementModule.cs` 2268, the UDP handler, and 2300, the
//! `EstateChangeInfo` cap, which `TerrainFrame::estate_flag_write` answers from
//! one door; and the access delta worker's idle flush at 871, which the frame's
//! `EstateAccessDelta` arm answers with a single admission once every branch —
//! the manager commit the region's staff gate runs before the frame included —
//! has run. Q720's experience delta worker is the fourth and rides the same
//! door: its frame arm admits one write from the same `changed` flag the access
//! arm's does, so a row the store holds never disagrees with the model on the
//! three Experience lists. The pin runs the first two on whichever thread the
//! request arrived on and the third and fourth on a `WorkManager` thread-pool
//! thread (834, 839, 1339). Ferroan answers all of them from the frame thread,
//! which runs on its own thread and not as an async task (D6), holds the scene
//! while circuits do the I/O (D39), and for which Q803's settings save is this
//! shape for the same reason.
//!
//! The job carries the **whole row** and not a patch, because that is what the
//! pin stores: one live `EstateSettings` object, mutated in place by the
//! handler and handed to the store as it is. A patch would need the store to
//! read the row first, and the pin's read is at region load and at
//! `ReloadEstateData`, not at every write.
//!
//! [`estate_row_for_write`] is therefore an overlay and not a merge of two
//! competing sources. The live model carries twenty-five of the row's
//! twenty-eight columns and all seven of its lists since Q720; the other three
//! columns (`UseGlobalTime`, `FixedSun`, `SunPosition`) have no field on
//! [`EstateInfo`] at all, so [`crate::region_info::EstateInfo::from_stored`]
//! drops them at load and nothing in the frame writes them. Building the job
//! from the model alone would store zeroes for all three, which is the one way
//! this row could have been wrong in a way no viewer sees: the estate floater
//! reads none of them. The base row the region loaded at startup supplies them,
//! and every field the model *does* carry is overlaid on top, so each column
//! has exactly one source and the two never have to agree.
//!
//! The three Experience lists moved from the base's side to the model's when
//! Q720's delta worker began writing them (`execExpDeltaRequests` 1312, store
//! 1339, the call site this module's opening paragraph already names): a list
//! the frame had changed and the overlay left on the base would be stored back
//! as it was loaded, so the change would vanish at the next write of any kind.
//! `from_stored` reads them and the overlay takes the model's, which is what
//! the pin's one live `EstateSettings` object does for its own three lists.
//!
//! `regions` is the read side of `estate_map` and is not written by
//! [`write_estate`](crate::estate_store) at all — that table is
//! [`link_region`](crate::estate_store)'s — so the base's copy simply rides
//! along.

use crate::estate_store::StoredEstate;
use crate::region_info::EstateInfo;

/// How many estate writes the frame thread may admit and the region's writer
/// may not have stored yet (Q723), reported as `estate.write-queue`. The pin
/// has no queue — `StoreEstateSettings` is a synchronous call on whichever
/// thread makes it — so the number is Ferroan's, and its own
/// [docs/limits/estate.write-queue.md](../../../docs/limits/estate.write-queue.md)
/// entry gives the reasoning against the two sibling bounds.
pub const ESTATE_WRITE_JOBS: usize = 8;

/// One admitted estate write: the whole row to store, built on the frame
/// thread by [`estate_row_for_write`] and stored by the region's writer.
///
/// No answer channel. The pin's `StoreEstateSettings` returns `void` and
/// prints nothing on failure — `SQLiteEstateData.StoreEstateSettings` (230-270)
/// lets the driver's exception reach the caller, and the two flag handlers and
/// the access delta worker do not catch it — so there is nothing for a reply to
/// carry, and no caller that could take one: Ferroan answers all three from the
/// frame thread, which cannot await. A failed write reaches the operator through the
/// `tracing` line the region's writer logs and through the row the store is
/// left in, and the live model keeps the change exactly as the pin's object
/// does.
#[derive(Clone, Debug, PartialEq)]
pub struct EstateWriteJob {
    /// The row to store, settings and all seven lists.
    pub row: StoredEstate,
    /// Whether the region's writer raises the pin's `TriggerEstateInfoChange`
    /// once this row is stored (Q720). The experience delta's flush does
    /// (`EstateManagementModule.cs` 1341, after the store loop at 1338-1339) and
    /// no other of this crate's three admits does: the flag write's raiser lives
    /// on the caller's side, which raises it once the frame has answered
    /// (`crates/ferroan-region/src/estate_change_info.rs`, the pin's 2275 and
    /// 2304), and the access delta's flush has no raiser of its own yet (Q719's,
    /// the pin's 873). A store that throws skips the pin's raiser — the
    /// exception leaves the loop before 1341 — so the writer raises it only
    /// where its own store succeeded.
    pub notify: bool,
}

/// The queue the region's estate writer drains. Handed out once by
/// [`TerrainFrame::estate_write_inbox`](crate::TerrainFrame::estate_write_inbox).
pub type EstateWriteInbox = tokio::sync::mpsc::Receiver<EstateWriteJob>;

/// The frame's estate-write queue and the handle side of it.
pub(crate) fn estate_write_channel() -> (tokio::sync::mpsc::Sender<EstateWriteJob>, EstateWriteInbox)
{
    // The guard for the one writer task, sized by [`ESTATE_WRITE_JOBS`].
    tokio::sync::mpsc::channel(ESTATE_WRITE_JOBS)
}

/// The row one estate write stores: `base` with every field the live model
/// carries overlaid on it.
///
/// `None` when the region loaded no estate row, which is the fresh-grid case
/// [`open_stored_estate_on`](crate::open_stored_estate_on) answers for a region
/// with no `estate_map` link. Nothing is queued then, and the divergence is
/// recorded rather than papered over: the pin's `Scene.LoadEstateSettings`
/// (`Scene.cs` 940-947) leaves a fresh `EstateSettings` on the model with
/// `EstateID` 0 when the store has no row, and a viewer's flag change then runs
/// `StoreEstateSettings` against that 0 — an `UPDATE` that matches nothing on
/// SQLite and PostgreSQL, and a `REPLACE` that inserts a row keyed 0 on MySQL.
/// [`write_estate`](crate::estate_store) refuses `EstateID` 0 before it writes,
/// so Ferroan stores nothing at all here.
///
/// The overlay is total over the twenty-five columns and all seven lists
/// [`EstateInfo`] carries, `estate_id` included, and leaves the other three
/// columns and `regions` on the base.
pub fn estate_row_for_write(base: &StoredEstate, live: &EstateInfo) -> StoredEstate {
    let mut row = base.clone();
    row.estate_id = live.estate_id;
    row.name = live.estate_name.clone();
    row.owner = live.owner;
    row.abuse_email = live.abuse_email.clone();
    row.parent_estate_id = live.parent_estate_id;
    row.price_per_meter = live.price_per_meter;
    row.redirect_grid_x = live.redirect_grid_x;
    row.redirect_grid_y = live.redirect_grid_y;
    row.billable_factor = live.billable_factor;
    row.allow_voice = live.allow_voice;
    row.allow_landmark = live.allow_landmark;
    row.allow_set_home = live.allow_set_home;
    row.allow_direct_teleport = live.allow_direct_teleport;
    row.allow_environment_override = live.allow_environment_override;
    row.allow_parcel_changes = live.allow_parcel_changes;
    row.deny_anonymous = live.deny_anonymous;
    row.deny_identified = live.deny_identified;
    row.deny_transacted = live.deny_transacted;
    row.abuse_email_to_estate_owner = live.abuse_email_to_estate_owner;
    row.block_dwell = live.block_dwell;
    row.estate_skip_scripts = live.estate_skip_scripts;
    row.reset_home_on_teleport = live.reset_home_on_teleport;
    row.tax_free = live.tax_free;
    row.public_access = live.public_access;
    row.deny_minors = live.deny_minors;
    row.managers = live.managers.clone();
    row.users = live.allowed.clone();
    row.groups = live.groups.clone();
    row.bans = live.bans.clone();
    row.allowed_experiences = live.allowed_experiences.clone();
    row.key_experiences = live.key_experiences.clone();
    row.blocked_experiences = live.blocked_experiences.clone();
    row
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    /// The three columns the live model does not carry keep the base row's
    /// values, and the twenty-five columns and seven lists it does carry take
    /// the model's. A write built from the model alone would zero the three,
    /// and no viewer reads any of them, so this is the assertion the module's
    /// document exists for. The three Experience lists joined the model's side
    /// in Q720: a delta the frame committed and the overlay left on the base
    /// would be stored back as it was loaded.
    #[test]
    fn the_overlay_keeps_every_column_the_live_model_does_not_carry() {
        let base = StoredEstate {
            estate_id: 120,
            regions: vec![Uuid::from_u128(7)],
            name: "stored".to_owned(),
            owner: Uuid::from_u128(1),
            abuse_email: "stored@example.test".to_owned(),
            parent_estate_id: 3,
            price_per_meter: 11,
            redirect_grid_x: 12,
            redirect_grid_y: 13,
            billable_factor: 1.5,
            sun_position: 0.75,
            allow_landmark: true,
            allow_parcel_changes: true,
            allow_set_home: true,
            use_global_time: true,
            fixed_sun: true,
            allow_voice: true,
            allow_direct_teleport: true,
            deny_anonymous: false,
            deny_identified: false,
            deny_transacted: false,
            abuse_email_to_estate_owner: false,
            block_dwell: false,
            estate_skip_scripts: false,
            reset_home_on_teleport: false,
            tax_free: false,
            public_access: true,
            deny_minors: false,
            allow_environment_override: false,
            managers: vec![Uuid::from_u128(2)],
            users: vec![Uuid::from_u128(3)],
            groups: vec![Uuid::from_u128(4)],
            allowed_experiences: vec![Uuid::from_u128(5)],
            key_experiences: vec![Uuid::from_u128(6)],
            blocked_experiences: vec![Uuid::from_u128(8)],
            bans: Vec::new(),
        };
        let mut live = EstateInfo::from_stored(&base);
        live.estate_name = "changed".to_owned();
        live.allow_voice = false;
        live.managers.push(Uuid::from_u128(9));
        // Q720: the three Experience lists are the model's, so a change the
        // delta worker committed and a list the model emptied both reach the
        // row, and the base's copies of neither.
        live.allowed_experiences.push(Uuid::from_u128(21));
        live.key_experiences.clear();

        let row = estate_row_for_write(&base, &live);

        assert_eq!(row.sun_position, 0.75, "SunPosition has no model field");
        assert!(row.use_global_time, "UseGlobalTime has no model field");
        assert!(row.fixed_sun, "FixedSun has no model field");
        assert_eq!(
            row.allowed_experiences,
            vec![Uuid::from_u128(5), Uuid::from_u128(21)]
        );
        assert!(row.key_experiences.is_empty(), "the model emptied it");
        assert_eq!(row.blocked_experiences, vec![Uuid::from_u128(8)]);
        assert_eq!(row.regions, vec![Uuid::from_u128(7)]);
        assert_eq!(row.estate_id, 120);
        assert_eq!(row.name, "changed");
        assert!(!row.allow_voice);
        assert_eq!(row.managers.len(), 2);
        // The base is untouched: the job owns its row and the next write still
        // has the loaded one to overlay onto.
        assert_eq!(base.name, "stored");
        assert_eq!(base.managers.len(), 1);
    }
}

#[cfg(test)]
mod frame_tests {
    //! The frame half of the queue, driven over a real frame: the two doors that
    //! admit — the estate flag write and the access delta — the region with no
    //! base row, the reload that replaces the base, and the bound.
    //!
    //! The overlay test in the module above builds a row out of two structures
    //! and says nothing about whether anything ever calls it. These do.

    use super::*;
    use crate::estate::{
        ESTATE_ACCESS_LIMIT, EstateAccessListDelta, EstateBansDelta, EstateDeltaSend,
        EstateGroupsDelta, EstateManagersReply,
    };
    use crate::estate_flag_write::{EstateFlagInput, EstateFlagWrite};
    use crate::estate_store::{EstateBan, default_stored};
    use crate::frame::TerrainFrame;
    use crate::region_info::RegionInfoModel;
    use uuid::Uuid;

    /// A base row whose three model-less columns and whose seven lists are all
    /// off the fresh defaults, so a write built from the model alone reddens
    /// every assert below instead of matching what a zeroed row would carry. The
    /// lists are the model's since Q720, so `frame_with` hands them to the model
    /// and the base keeps its own copies to be told apart from.
    fn base() -> StoredEstate {
        let mut row = default_stored(120);
        row.regions = vec![Uuid::from_u128(7)];
        row.name = " North Estate ".to_owned();
        row.owner = Uuid::from_u128(1);
        row.sun_position = 1.0 / 3.0;
        row.use_global_time = true;
        row.fixed_sun = true;
        row.allowed_experiences = vec![Uuid::from_u128(5)];
        row.key_experiences = vec![Uuid::from_u128(6)];
        row.blocked_experiences = vec![Uuid::from_u128(8)];
        row.managers = vec![Uuid::from_u128(2)];
        row.users = vec![Uuid::from_u128(3)];
        row.groups = vec![Uuid::from_u128(4)];
        row
    }

    /// The nine flags `HandleEstateChangeInfo`'s word assigns
    /// (`EstateManagementModule.cs` 2220-2266), every one of them against the
    /// fresh default the base row carries, so each assert below can only pass if
    /// the assignment landed on the model and the overlay carried it.
    fn write() -> EstateFlagWrite {
        EstateFlagWrite {
            public_access: false,
            tax_free: true,
            allow_environment_override: true,
            allow_direct_teleport: false,
            deny_anonymous: true,
            deny_identified: Some(true),
            deny_transacted: Some(true),
            allow_voice: false,
            deny_minors: true,
        }
    }

    /// One UDP flag write through the frame, waited for the way a delivery
    /// thread waits: the frame's own thread runs the handler and the admit.
    fn flag_change(frame: &TerrainFrame) {
        frame
            .estate_flag_write(EstateFlagInput::Udp {
                write: write(),
                agent: Uuid::from_u128(9),
                invoice: Uuid::from_u128(10),
            })
            .expect("the write posts")
            .blocking_wait()
            .expect("the write runs");
    }

    /// A frame with the base installed and the model built over it, in the
    /// production order `stage_estate` runs, and the queue taken once the way
    /// the region's writer takes it.
    fn frame_with(row: &StoredEstate) -> (TerrainFrame, EstateWriteInbox) {
        let frame = TerrainFrame::start_without_map().expect("the frame starts");
        let inbox = frame
            .estate_write_inbox()
            .expect("the frame owns one estate queue");
        frame
            .set_estate_base(Some(row.clone()))
            .expect("the base posts")
            .blocking_wait()
            .expect("the base installs");
        frame
            .set_region_info_model(RegionInfoModel {
                estate: EstateInfo::from_stored(row),
                ..Default::default()
            })
            .expect("the model posts")
            .blocking_wait()
            .expect("the model installs");
        (frame, inbox)
    }

    /// The UDP flag write — the pin's `HandleEstateChangeInfo`, whose store is at
    /// `EstateManagementModule.cs` 2268 — admits one row carrying the nine flags
    /// the write assigned and every column and list the live model does not
    /// carry. This is the row's own closing case seen from the frame's side: the
    /// viewer's change reaches the store, and the three columns no viewer reads
    /// survive it.
    #[test]
    fn a_viewer_flag_change_admits_one_row_carrying_the_change_and_the_base_s_columns() {
        let base = base();
        let (frame, mut inbox) = frame_with(&base);
        // The model a Q720 delta has committed onto, which is not the one the
        // region loaded: each of the three Experience lists differs from the
        // base's, so an overlay that left them on the base reddens the asserts
        // below instead of matching what they were loaded with.
        frame
            .set_region_info_model(RegionInfoModel {
                estate: EstateInfo {
                    allowed_experiences: vec![Uuid::from_u128(21)],
                    key_experiences: vec![Uuid::from_u128(22), Uuid::from_u128(23)],
                    blocked_experiences: Vec::new(),
                    ..EstateInfo::from_stored(&base)
                },
                ..Default::default()
            })
            .expect("the model posts")
            .blocking_wait()
            .expect("the model installs");

        flag_change(&frame);

        let job = inbox
            .try_recv()
            .expect("the flag change admitted one write");
        // The nine, each against the base's fresh default.
        assert!(!job.row.public_access);
        assert!(job.row.tax_free);
        assert!(job.row.allow_environment_override);
        assert!(!job.row.allow_direct_teleport);
        assert!(job.row.deny_anonymous);
        assert!(job.row.deny_identified);
        assert!(job.row.deny_transacted);
        assert!(!job.row.allow_voice);
        assert!(job.row.deny_minors);
        // The three the model does not carry, and `regions`, which no write moves.
        assert_eq!(job.row.sun_position, 1.0 / 3.0);
        assert!(job.row.use_global_time);
        assert!(job.row.fixed_sun);
        assert_eq!(job.row.regions, vec![Uuid::from_u128(7)]);
        // The three Experience lists, which the model carries since Q720 and
        // which therefore arrive as the installed model holds them and not as
        // the base was loaded.
        assert_eq!(job.row.allowed_experiences, vec![Uuid::from_u128(21)]);
        assert_eq!(
            job.row.key_experiences,
            vec![Uuid::from_u128(22), Uuid::from_u128(23)]
        );
        assert!(job.row.blocked_experiences.is_empty());
        // And the rest of the row, which the model does carry.
        assert_eq!(job.row.estate_id, 120);
        assert_eq!(job.row.name, " North Estate ");
        assert_eq!(job.row.owner, Uuid::from_u128(1));
        assert_eq!(job.row.parent_estate_id, 1);
        assert_eq!(job.row.price_per_meter, 1);
        assert_eq!(job.row.users, vec![Uuid::from_u128(3)]);
        assert!(inbox.try_recv().is_err(), "one change, one row");
    }

    /// The manager branch commits the list onto the live model as well as the
    /// parcel mirror, and admits. The pin needs no such write because its one
    /// live `EstateSettings` *is* what the gate mutated
    /// (`EstateManagementModule.cs` 1237, 1258); without it an estate write built
    /// from the model would store the manager list the region loaded and not the
    /// one this delta committed, which is the staleness docs/found/Q617.md
    /// records for Q715's floater and assigns here.
    #[test]
    fn a_manager_delta_commits_the_list_onto_the_model_and_admits_one_row() {
        let base = base();
        let (frame, mut inbox) = frame_with(&base);
        let added = Uuid::from_u128(11);

        frame
            .estate_access_delta(
                Uuid::from_u128(9),
                EstateDeltaSend {
                    managers: Some(EstateManagersReply {
                        invoice: Uuid::from_u128(77),
                        managers: vec![Uuid::from_u128(2), added],
                    }),
                    ..Default::default()
                },
            )
            .expect("the delta posts")
            .blocking_wait()
            .expect("the delta runs");

        let job = inbox.try_recv().expect("the delta admitted one write");
        assert_eq!(job.row.managers, vec![Uuid::from_u128(2), added]);
        // The base keeps the list it loaded: the next delta overlays onto it and
        // the two never have to agree.
        assert_eq!(base.managers, vec![Uuid::from_u128(2)]);
    }

    /// The allow branch's add admits, and the ban row the add takes away goes
    /// with it (987): one row carrying both, because the pin stores the one live
    /// object and not a patch.
    #[test]
    fn an_allow_add_admits_one_row_carrying_the_ban_row_it_took_away() {
        let mut base = base();
        base.bans = vec![EstateBan {
            banned: Uuid::from_u128(20),
            banner: Uuid::from_u128(21),
            time: 1_700_000_000,
        }];
        let (frame, mut inbox) = frame_with(&base);

        frame
            .estate_access_delta(
                Uuid::from_u128(9),
                EstateDeltaSend {
                    access: Some(EstateAccessListDelta {
                        invoice: Uuid::from_u128(77),
                        target: Uuid::from_u128(20),
                        add: true,
                        remove: false,
                        need_reply: false,
                    }),
                    ..Default::default()
                },
            )
            .expect("the delta posts")
            .blocking_wait()
            .expect("the delta runs");

        let job = inbox.try_recv().expect("the allow add admitted one write");
        assert_eq!(job.row.users, vec![Uuid::from_u128(3), Uuid::from_u128(20)]);
        assert!(
            job.row.bans.is_empty(),
            "the add took the ban row with it (987)"
        );
    }

    /// The allow branch's remove admits on the found path: `RemoveEstateUser`
    /// (333-336) at 1008 takes the first occurrence and a miss is silent, and
    /// 1009 marks the changed settings, so the row carries the list without
    /// the entry the remove took.
    #[test]
    fn an_allow_remove_admits_one_row_carrying_the_list_without_the_entry() {
        let base = base();
        let (frame, mut inbox) = frame_with(&base);

        frame
            .estate_access_delta(
                Uuid::from_u128(9),
                EstateDeltaSend {
                    access: Some(EstateAccessListDelta {
                        invoice: Uuid::from_u128(77),
                        target: Uuid::from_u128(3),
                        add: false,
                        remove: true,
                        need_reply: false,
                    }),
                    ..Default::default()
                },
            )
            .expect("the delta posts")
            .blocking_wait()
            .expect("the delta runs");

        let job = inbox
            .try_recv()
            .expect("the allow remove admitted one write");
        assert!(job.row.users.is_empty(), "the remove took the entry");
        assert!(inbox.try_recv().is_err(), "one delta, one row");
    }

    /// The allow remove's miss admits too: 1009 and 1011-1012 run found or
    /// not, so the pin stores the list unchanged - as the group remove's miss
    /// does, and unlike the ban remove's miss, which alerts and marks nothing.
    #[test]
    fn an_allow_remove_miss_admits_the_list_it_loaded_anyway() {
        let base = base();
        let (frame, mut inbox) = frame_with(&base);

        frame
            .estate_access_delta(
                Uuid::from_u128(9),
                EstateDeltaSend {
                    access: Some(EstateAccessListDelta {
                        invoice: Uuid::from_u128(77),
                        target: Uuid::from_u128(11),
                        add: false,
                        remove: true,
                        need_reply: false,
                    }),
                    ..Default::default()
                },
            )
            .expect("the delta posts")
            .blocking_wait()
            .expect("the delta runs");

        let job = inbox
            .try_recv()
            .expect("the allow remove miss admitted one write");
        assert_eq!(job.row.users, vec![Uuid::from_u128(3)]);
        assert!(inbox.try_recv().is_err(), "one delta, one row");
    }

    /// The group add admits (Q723): the pin's `changed[thisEstateID]` at 1041
    /// rides the group branch's add below the cap, and the flush stores the row
    /// at 871. A branch that committed the list onto the model but not this
    /// flag would leave the viewer's group answering the model until the
    /// restart and the store without it after.
    #[test]
    fn a_group_add_admits_one_row_carrying_the_committed_group_list() {
        let base = base();
        let (frame, mut inbox) = frame_with(&base);
        let added = Uuid::from_u128(11);

        frame
            .estate_access_delta(
                Uuid::from_u128(9),
                EstateDeltaSend {
                    groups: Some(EstateGroupsDelta {
                        invoice: Uuid::from_u128(77),
                        target: added,
                        add: true,
                        remove: false,
                    }),
                    ..Default::default()
                },
            )
            .expect("the delta posts")
            .blocking_wait()
            .expect("the delta runs");

        let job = inbox.try_recv().expect("the group add admitted one write");
        assert_eq!(job.row.groups, vec![Uuid::from_u128(4), added]);
        // The base keeps the list it loaded: the next delta overlays onto it
        // and the two never have to agree, as the manager delta's test holds.
        assert_eq!(base.groups, vec![Uuid::from_u128(4)]);
        assert!(inbox.try_recv().is_err(), "one delta, one row");
    }

    /// The group remove admits on the found path: 1061 marks the changed
    /// settings, and the row carries the list without the entry the remove
    /// took (`RemoveEstateGroup` 352-355).
    #[test]
    fn a_group_remove_admits_one_row_carrying_the_list_without_the_entry() {
        let base = base();
        let (frame, mut inbox) = frame_with(&base);

        frame
            .estate_access_delta(
                Uuid::from_u128(9),
                EstateDeltaSend {
                    groups: Some(EstateGroupsDelta {
                        invoice: Uuid::from_u128(77),
                        target: Uuid::from_u128(4),
                        add: false,
                        remove: true,
                    }),
                    ..Default::default()
                },
            )
            .expect("the delta posts")
            .blocking_wait()
            .expect("the delta runs");

        let job = inbox
            .try_recv()
            .expect("the group remove admitted one write");
        assert!(job.row.groups.is_empty(), "the remove took the entry");
        assert!(inbox.try_recv().is_err(), "one delta, one row");
    }

    /// The group remove's miss admits too: 1061 and 1063 run found or not, so
    /// the pin stores the list unchanged. That is the asymmetry with the ban
    /// remove's miss below, which alerts and marks nothing.
    #[test]
    fn a_group_remove_miss_admits_the_list_it_loaded_anyway() {
        let base = base();
        let (frame, mut inbox) = frame_with(&base);

        frame
            .estate_access_delta(
                Uuid::from_u128(9),
                EstateDeltaSend {
                    groups: Some(EstateGroupsDelta {
                        invoice: Uuid::from_u128(77),
                        // Not on the list: `List.Remove` answers false and
                        // nothing reads it.
                        target: Uuid::from_u128(11),
                        add: false,
                        remove: true,
                    }),
                    ..Default::default()
                },
            )
            .expect("the delta posts")
            .blocking_wait()
            .expect("the delta runs");

        let job = inbox.try_recv().expect("the miss still admits");
        assert_eq!(job.row.groups, vec![Uuid::from_u128(4)]);
        assert!(inbox.try_recv().is_err(), "one delta, one row");
    }

    /// The ban add admits: 1135 marks the changed settings on the commit path,
    /// and the row carries the ban row `AddBan` stored (1126-1133), stamped
    /// with the pin's `Util.UnixTimeSinceEpoch()` (1143-1148) through the
    /// frame's wall seam, so the assert is the number and not a bound on the
    /// host clock.
    #[test]
    fn a_ban_add_admits_one_row_carrying_the_ban_row_it_stored() {
        let base = base();
        let (frame, mut inbox) = frame_with(&base);
        frame.set_wallclock_override(Some(1_700_000_000_i64 * 1_000_000_000));
        let banned = Uuid::from_u128(20);

        frame
            .estate_access_delta(
                Uuid::from_u128(9),
                EstateDeltaSend {
                    bans: Some(EstateBansDelta {
                        invoice: Uuid::from_u128(77),
                        target: banned,
                        add: true,
                        remove: false,
                        target_is_admin: false,
                        need_reply: false,
                    }),
                    ..Default::default()
                },
            )
            .expect("the delta posts")
            .blocking_wait()
            .expect("the delta runs");

        let job = inbox.try_recv().expect("the ban add admitted one write");
        assert_eq!(
            job.row.bans,
            vec![EstateBan {
                banned,
                banner: Uuid::from_u128(9),
                time: 1_700_000_000,
            }],
            "the row the pin's `AddBan` stored, stamped through the seam"
        );
        assert!(inbox.try_recv().is_err(), "one delta, one row");
    }

    /// The ban remove admits on the found path: 1191 marks it, and the row
    /// carries the list with every row the target held gone - `RemoveBan`
    /// (448-452) iterates a copy and takes all matches. Two rows carry the
    /// one id: the store can hold them (D145's load keeps every row), and the
    /// removal takes both and leaves the other target's row as it was.
    #[test]
    fn a_ban_remove_admits_one_row_carrying_the_list_without_the_targets_rows() {
        let mut base = base();
        base.bans = vec![
            EstateBan {
                banned: Uuid::from_u128(20),
                banner: Uuid::from_u128(21),
                time: 1_700_000_000,
            },
            EstateBan {
                banned: Uuid::from_u128(20),
                banner: Uuid::from_u128(21),
                time: 1_700_000_001,
            },
            EstateBan {
                banned: Uuid::from_u128(22),
                banner: Uuid::from_u128(21),
                time: 1_700_000_002,
            },
        ];
        let (frame, mut inbox) = frame_with(&base);

        frame
            .estate_access_delta(
                Uuid::from_u128(9),
                EstateDeltaSend {
                    bans: Some(EstateBansDelta {
                        invoice: Uuid::from_u128(77),
                        target: Uuid::from_u128(20),
                        add: false,
                        remove: true,
                        target_is_admin: false,
                        need_reply: false,
                    }),
                    ..Default::default()
                },
            )
            .expect("the delta posts")
            .blocking_wait()
            .expect("the delta runs");

        let job = inbox.try_recv().expect("the ban remove admitted one write");
        assert_eq!(
            job.row.bans,
            vec![EstateBan {
                banned: Uuid::from_u128(22),
                banner: Uuid::from_u128(21),
                time: 1_700_000_002,
            }],
            "every matching row went, the other stayed as it was"
        );
        assert!(inbox.try_recv().is_err(), "one delta, one row");
    }

    /// The ban remove's miss admits nothing: 1192-1195 alerts and marks
    /// nothing, so a store row here would be a write the pin never made.
    #[test]
    fn a_ban_remove_miss_admits_nothing() {
        let base = base();
        let (frame, mut inbox) = frame_with(&base);

        frame
            .estate_access_delta(
                Uuid::from_u128(9),
                EstateDeltaSend {
                    bans: Some(EstateBansDelta {
                        invoice: Uuid::from_u128(77),
                        // Not on the list: the branch alerts and runs on.
                        target: Uuid::from_u128(20),
                        add: false,
                        remove: true,
                        target_is_admin: false,
                        need_reply: false,
                    }),
                    ..Default::default()
                },
            )
            .expect("the delta posts")
            .blocking_wait()
            .expect("the delta runs");

        assert!(
            inbox.try_recv().is_err(),
            "the miss alerts and stores nothing (1192-1195)"
        );
    }

    /// A region with no estate row admits nothing. The pin would run
    /// `StoreEstateSettings` against the fresh `EstateSettings`' `EstateID` 0 — an
    /// `UPDATE` matching nothing on SQLite and PostgreSQL and a `REPLACE`
    /// inserting a row keyed 0 on MySQL — and [`write_estate`] refuses that id
    /// before it writes, so the frame queues nothing and reports
    /// nothing: a region with no estate is not a bound hit.
    #[test]
    fn a_region_with_no_base_row_admits_nothing() {
        let frame = TerrainFrame::start_without_map().expect("the frame starts");
        let mut inbox = frame
            .estate_write_inbox()
            .expect("the frame owns one estate queue");
        // The model carries an estate id and the frame carries no row: this is
        // the fresh grid, where `open_stored_estate_on` found no `estate_map`
        // link and `stage_estate` installed `None`.
        frame
            .set_region_info_model(RegionInfoModel {
                estate: EstateInfo {
                    estate_id: 120,
                    ..Default::default()
                },
                ..Default::default()
            })
            .expect("the model posts")
            .blocking_wait()
            .expect("the model installs");

        flag_change(&frame);

        assert!(
            inbox.try_recv().is_err(),
            "no base row, no admission: the write would carry EstateID 0"
        );
        // The model still carries the change, which is the pin's own split seen
        // from this side: its object is changed and its row is not, and a
        // viewer's next `RegionInfo` reads the changed one.
        let (live, _) = frame.region_info_state().unwrap().blocking_wait().unwrap();
        assert!(!live.estate.public_access);
        assert!(live.estate.tax_free);
    }

    /// The bound. Eight admitted rows fill the queue, the ninth is refused and
    /// reports `estate.write-queue`, and the eight stay in it in the order they
    /// were admitted — which is what keeps two writes in a row in the order the
    /// viewer made them, since all of them arrive on the frame's one queue.
    #[test]
    fn a_full_queue_refuses_the_ninth_write_and_reports_the_bound() {
        // Held for the whole test: `ferroan_limit_hits_total` is process-global
        // and cargo runs one binary's tests in parallel, so the count below is
        // only this test's while the lock held is.
        let _limits = crate::parcels::limits_lock();
        let refusals = || crate::parcels::limit_hits(ferroan_diag::ESTATE_WRITE_QUEUE, "refuse");
        let base = base();
        let (frame, mut inbox) = frame_with(&base);

        let before = refusals();
        for _ in 0..ESTATE_WRITE_JOBS {
            flag_change(&frame);
        }
        assert_eq!(refusals(), before, "a queue with room reports nothing");

        flag_change(&frame);
        assert_eq!(refusals(), before + 1, "the ninth admission is the bound");

        let mut held = 0;
        while inbox.try_recv().is_ok() {
            held += 1;
        }
        assert_eq!(held, ESTATE_WRITE_JOBS, "the eight stay, in order");
        assert!(inbox.try_recv().is_err(), "the ninth was refused, not held");
    }

    /// A delta that changes nothing admits nothing. The owner-only gate's refusal
    /// and the full-list alert are the pin's cases where `changed` stays empty and
    /// the flush at 871 stores nothing, so an admit here would write a row the
    /// pin never wrote.
    #[test]
    fn a_delta_that_changes_nothing_admits_nothing() {
        let mut base = base();
        base.users = (0..ESTATE_ACCESS_LIMIT)
            .map(|index| Uuid::from_u128(1000 + index as u128))
            .collect();
        let (frame, mut inbox) = frame_with(&base);

        frame
            .estate_access_delta(
                Uuid::from_u128(9),
                EstateDeltaSend {
                    access: Some(EstateAccessListDelta {
                        invoice: Uuid::from_u128(77),
                        target: Uuid::from_u128(20),
                        add: true,
                        remove: false,
                        need_reply: false,
                    }),
                    ..Default::default()
                },
            )
            .expect("the delta posts")
            .blocking_wait()
            .expect("the delta runs");

        assert!(
            inbox.try_recv().is_err(),
            "a full list alerts and stores nothing"
        );
    }

    /// The reload replaces the model and the base in one step, and the write the
    /// next admission builds overlays the row that read returned and not the one
    /// the region started on. `Scene.ReloadEstateData` (`Scene.cs` 6319-6332 at
    /// Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) assigns
    /// `RegionInfo.EstateSettings` at 6327 and re-reads the store behind it, and
    /// Ferroan's one `Request::SwapEstate` carries both halves so no write can
    /// admit between them. The row below is unlike the first one on every column
    /// this can see, so a base the swap left behind reddens the six the live
    /// model does not carry and a model the swap left behind reddens the three it
    /// does.
    #[test]
    fn a_reload_replaces_the_write_base_and_the_next_write_overlays_it() {
        let (frame, mut inbox) = frame_with(&base());
        let mut reloaded = default_stored(121);
        reloaded.regions = vec![Uuid::from_u128(17)];
        reloaded.name = " South Estate ".to_owned();
        reloaded.owner = Uuid::from_u128(11);
        reloaded.sun_position = 2.0 / 3.0;
        reloaded.use_global_time = false;
        reloaded.fixed_sun = false;
        reloaded.allowed_experiences = vec![Uuid::from_u128(15)];
        reloaded.key_experiences = vec![Uuid::from_u128(16)];
        reloaded.blocked_experiences = vec![Uuid::from_u128(18)];

        frame
            .swap_estate(EstateInfo::from_stored(&reloaded), Some(reloaded.clone()))
            .expect("the reload posts")
            .blocking_wait()
            .expect("the reload runs");

        let (live, _) = frame
            .region_info_state()
            .expect("the model is readable")
            .blocking_wait()
            .expect("the model reads");
        assert_eq!(live.estate.estate_id, 121, "the model took the reload");
        assert_eq!(live.estate.estate_name, " South Estate ");

        flag_change(&frame);

        let job = inbox
            .try_recv()
            .expect("the write after the reload admitted one row");
        // The six the live model does not carry, and `regions`, which only
        // `link_region` writes: each from the row the reload returned, and each
        // a value the first base does not hold.
        assert_eq!(job.row.sun_position, 2.0 / 3.0);
        assert!(!job.row.use_global_time);
        assert!(!job.row.fixed_sun);
        assert_eq!(job.row.allowed_experiences, vec![Uuid::from_u128(15)]);
        assert_eq!(job.row.key_experiences, vec![Uuid::from_u128(16)]);
        assert_eq!(job.row.blocked_experiences, vec![Uuid::from_u128(18)]);
        assert_eq!(job.row.regions, vec![Uuid::from_u128(17)]);
        // The three the model does carry, from the model the reload installed.
        assert_eq!(job.row.estate_id, 121);
        assert_eq!(job.row.name, " South Estate ");
        assert_eq!(job.row.owner, Uuid::from_u128(11));
        // And the nine the write assigned, which neither row carries.
        assert!(!job.row.public_access);
        assert!(job.row.tax_free);
        assert!(job.row.deny_anonymous);
        assert!(job.row.deny_minors);
        assert!(inbox.try_recv().is_err(), "one reload, one write");
    }
}
