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
//   Source/OpenSim.Region.CoreModules/World/Land/LandManagementModule.cs
//     (ClientOnSetHome 2646-2696: the two refusals ahead of the chain 2650-2654,
//     the gathered data 2656-2660, the allow chain 2662-2673 and the four
//     outcomes after it 2675-2692)
//   Source/OpenSim.Region.CoreModules/Framework/UserManagement/UserManagementModule.cs
//     (IsLocalGridUser 1312-1335, GetUserUUI 968-987, GetUser 995-1082)
//   Source/OpenSim.Region.CoreModules/World/Permissions/PermissionsModule.cs
//     (IsAdministrator 617-632, IsGridAdministrator 640-660)
//   Source/OpenSim.Region.Framework/Scenes/Scene.Permissions.cs
//     (IsGod 883-895, IsAdministrator 911-923)
//   Source/OpenSim.Region.CoreModules/Avatar/Dialog/DialogModule.cs
//     (SendAlertToUser 84-87)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// GroupPowers.AllowSetHome 1<<28 follows the pin's own assembly, the reading
// `frame::scene_parcel_media_music` records at its `ALLOW_SET_HOME_POWER` and
// `TASKS.md`'s P5.9a row; `tools/set-home-oracle` carries the number as a case
// input rather than a name, so the fixture names the bit the pin compares.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! `LandManagementModule.ClientOnSetHome` (2646-2696): the set-home decision
//! behind the UDP `SetStartLocationRequest` (P5.9b, Q658b).
//!
//! The handler is one total function of eight facts, and this module is that
//! function. The pin runs it on the caller's thread; three of its reads block —
//! `IsLocalGridUser` and `GetUserUUI` over the account and grid user services
//! (`UserManagementModule.cs` 1326-1334, 1024, 1045), and the write itself
//! (2684) — so in Ferroan the frame freezes what it can read locally and the
//! region's worker answers the rest. Both halves run `set_home_step` over the
//! same `SetHomeFacts`, and the worker is what posts the alert back, so the
//! decision is one code path and not two.
//!
//! The write is the one read the function cannot take as a fact: it has not
//! happened when the chain is decided. So the module answers the pin's ladder
//! in two pieces — [`set_home_step`] for everything up to and including the
//! identifier's two refusals (2650-2682), and [`set_home_written`] for the two
//! alerts the write's own boolean answers (2684-2692) — and the worker calls
//! them in that order.
//!
//! The chain on its own is [`set_home_chain`], which [`set_home_step`] calls
//! between its two refusals and its ladder. The worker calls it too, and only
//! then reads the identifier: the pin asks `GetUserUUI` inside the allow branch
//! (2675), and there the answer costs a service call the pin's own cache makes
//! free. One chain, three callers, no copy of it.
//!
//! The order is the pin's. The two refusals ahead of the chain (2650-2654) run
//! first: no parcel at the position, or no GridUser service to write to, each
//! answers the bare failure. Then the chain (2662-2673): the locality read is
//! required and every other arm is an alternative, so a stranger is refused
//! even on land the telehub allow would carry. Then the four outcomes after an
//! allow (2675-2692), in the pin's order: the lookup's own failure, a
//! universal user identifier that is not a bare uuid, the write's own answer,
//! and the failure the write answers.
//!
//! Two things the pin does not do, recorded in `docs/found/Q658b.md`:
//! `Permissions.IsAdministrator` and `Permissions.IsGod` both raise
//! `OnIsAdministrator` at this pin (`Scene.Permissions.cs` 883-895,
//! 911-923, subscribed once at `PermissionsModule.cs` 257), so the chain's two
//! first arms are one predicate here — this module carries both fields because
//! the port's shape has two installers and a future pin may separate them —
//! and the two `GetUserUUI` failures are not reachable through the account
//! path at all, `IsLocalGridUser` refusing a stranger before the chain runs.

/// The alert the pin speaks when the write answers true (2687). Its own comment
/// at 2686 names the reason the spelling matters: the viewer saves a home
/// screenshot from it. `ferroan-client`'s `entity_feed` treats it as one of the
/// four alerts the viewer does not prefix.
pub const HOME_POSITION_SET: &str = "Home position set.";

/// The alert the pin speaks for the refusal ahead of the chain (2652) and for
/// the failure the write answers (2691) — the same string from two lines.
pub const SET_HOME_FAILED: &str = "Set Home request failed.";

/// The alert for a `GetUserUUI` that answered false (2675-2678). The pin's own
/// comment at 2677 states the intent the branch serves: do not set a home
/// position in this grid for a HG visitor.
pub const SET_HOME_LOOKUP_FAILED: &str = "Set Home request failed. (User Lookup)";

/// The alert for a user identifier that is not a bare uuid (2680-2682).
pub const SET_HOME_HG_FAILED: &str = "Set Home request failed. (HG visitor)";

/// The alert for a chain no arm admits to (2694-2695).
pub const SET_HOME_NOT_ALLOWED: &str =
    "You are not allowed to set your home location in this parcel.";

/// `GroupPowers.AllowSetHome`, 268435456 in the assembly the pin links, the one
/// power arm (c) of the chain tests (2671). `frame::scene_parcel_media_music`
/// carries the same number for the media powers table; `parcels::edit::powers`
/// is where the table itself lives.
pub const ALLOW_SET_HOME_POWER: u64 = 268_435_456;

/// The user identifier `GetUserUUI` (2675-2682) answered for the actor. The
/// three variants are the pin's three outcomes: the lookup's own failure, a
/// universal user identifier carrying a home grid, and the bare uuid the write
/// takes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UserIdentifier {
    /// `GetUserUUI` returned false, so the module could not name the user at
    /// all (`UserManagementModule.cs` 985-987: `GetUser` false or its `UserData`
    /// null).
    Lookup,
    /// A universal user identifier that is not a bare uuid (2680-2682): the
    /// text carries a home grid the pin will not write a home for. The text is
    /// carried so the refusal can name what it refused.
    Visitor(String),
    /// The bare uuid (2684): the identifier `SetHome`'s first argument.
    Resident(String),
}

/// What [`set_home_step`] reads: the eight facts the handler's two refusals,
/// its chain and the two refusals after an allow take, each field naming the
/// line it comes from. The write's own answer is not here, because the write
/// has not happened when this is read; the worker performs the write the step
/// asks for and then speaks [`set_home_written`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetHomeFacts {
    /// `GetLandObject(position)` answered a parcel (2649). The frame answers
    /// this one itself and never queues a job without it, so the worker reads
    /// `true`; the fixture drives `false` through this function because the pin
    /// speaks its alert from the handler.
    pub land: bool,
    /// `m_scene.GridUserService` is not null (2650). Unreachable in Ferroan:
    /// `crates/ferroan-region/src/config.rs` 779 makes
    /// `[GridUserService] GridUserServerURI` required, so a region either
    /// starts with one or does not start, and the worker reads `true`. The
    /// fixture drives `false` for the same reason it drives `land`.
    pub grid_user_service: bool,
    /// `IsLocalGridUser(remoteClient.AgentId)` (2664). At this pin the fresh
    /// branch answers true whenever the account service answers an account and
    /// never consults `LocalToGrid` (1326-1334); Ferroan has no
    /// `m_userCacheByID`, so the cached `u.IsLocal` and
    /// `IsResidentAwaitingAccount` branches (1317-1320, 1106-1109) have no
    /// counterpart and `docs/found/Q658b.md` records what that leaves.
    pub local_grid_user: bool,
    /// `Permissions.IsAdministrator(remoteClient.AgentId)` (2666).
    pub administrator: bool,
    /// `Permissions.IsGod(remoteClient.AgentId)` (2667).
    pub god: bool,
    /// The actor is the parcel's owner (2669): `AgentId.Equals(land.LandData.OwnerID)`.
    pub land_owner: bool,
    /// `remoteClient.GetGroupPowers(land.LandData.GroupID)` (2657), tested
    /// against `ALLOW_SET_HOME_POWER` at 2671.
    pub group_powers: u64,
    /// The region's telehub stands on that parcel (2659-2660, 2673): the group
    /// exists and `land.ContainsPoint` admits it. A zero
    /// `TelehubObject` and a uuid the graph does not hold both answer false.
    pub telehub_here: bool,
    /// What `GetUserUUI` answered (2675).
    pub identifier: UserIdentifier,
}

/// What the handler does with those facts, as far as the write itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SetHomeStep {
    /// `GridUserService.SetHome(userId, land.RegionUUID, position, lookAt)`
    /// (2684): the write goes out with the identifier the lookup answered. The
    /// region, the position and the look-at are the frame's and the packet's,
    /// not the decision's, so they travel with the job and not with the step.
    /// The alert the viewer gets is [`set_home_written`], spoken once the write
    /// has answered.
    Write { user_id: String },
    /// One of the four alerts the decision itself speaks, verbatim (2652,
    /// 2678, 2682, 2695). The fifth, `HOME_POSITION_SET`, is the write's own
    /// answer and not one of these.
    Alert(&'static str),
}

/// The pin's chain, in the pin's order (2650-2682). Total: every fact set has
/// one step, and the two refusals after an allow are the first two rungs of the
/// pin's `else if` ladder (2675-2682). The third rung is the write itself, so
/// it is not a fact and not a step: the worker performs it and then speaks
/// [`set_home_written`], which carries the ladder's last two rungs (2684-2692).
pub fn set_home_step(facts: &SetHomeFacts) -> SetHomeStep {
    if !facts.land || !facts.grid_user_service {
        return SetHomeStep::Alert(SET_HOME_FAILED);
    }
    if !set_home_chain(facts) {
        return SetHomeStep::Alert(SET_HOME_NOT_ALLOWED);
    }
    match &facts.identifier {
        UserIdentifier::Lookup => SetHomeStep::Alert(SET_HOME_LOOKUP_FAILED),
        UserIdentifier::Visitor(_) => SetHomeStep::Alert(SET_HOME_HG_FAILED),
        UserIdentifier::Resident(user_id) => SetHomeStep::Write {
            user_id: user_id.clone(),
        },
    }
}

/// 2662-2673 alone: the locality read the chain requires and the five
/// alternatives, in the pin's order. [`set_home_step`] calls it between its two
/// refusals and its identifier ladder, and the region's worker calls it before
/// it reads the identifier, because the pin reads that only inside the allow
/// branch (2675) and the read costs a service call. The two see the same
/// chain: one is this function behind the other's two `if`s.
pub fn set_home_chain(facts: &SetHomeFacts) -> bool {
    facts.local_grid_user
        && (facts.administrator
            || facts.god
            || facts.land_owner
            || facts.group_powers & ALLOW_SET_HOME_POWER == ALLOW_SET_HOME_POWER
            || facts.telehub_here)
}

/// The pin's last two rungs (2684-2692): the alert the write's own boolean
/// answers. True is 2687, whose comment names the spelling the viewer depends
/// on; false is 2691, the same bare failure the two refusals ahead of the chain
/// speak at 2652.
pub fn set_home_written(wrote: bool) -> &'static str {
    if wrote {
        HOME_POSITION_SET
    } else {
        SET_HOME_FAILED
    }
}

/// The float the viewer sends on an axis it means "where I stand"
/// (`LLClientView.cs` 9577). The pin's test is exact equality on the
/// float and not a range, so this is too.
pub const START_LOCATION_SENTRY: f32 = 255.5;

/// `LLClientView.HandleSetStartLocationRequest` (9570-9594), which runs before
/// the handler and is the packet's own workaround for a viewer limitation: an
/// axis carrying [`START_LOCATION_SENTRY`] means "where I stand", so the pin
/// substitutes the presence's absolute position for that axis. An axis the
/// presence does not carry keeps the sentinel, `TryGetScenePresence` answering
/// false leaving the packet alone; the look-at is never substituted, and the Z
/// axis is never substituted either.
pub fn substitute_start_location(position: [f32; 3], standing: Option<[f32; 3]>) -> [f32; 3] {
    let Some(standing) = standing else {
        return position;
    };
    [
        if position[0] == START_LOCATION_SENTRY {
            standing[0]
        } else {
            position[0]
        },
        if position[1] == START_LOCATION_SENTRY {
            standing[1]
        } else {
            position[1]
        },
        position[2],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every fact true, the shape the pin's chain takes to a write.
    fn admitted() -> SetHomeFacts {
        SetHomeFacts {
            land: true,
            grid_user_service: true,
            local_grid_user: true,
            administrator: false,
            god: false,
            land_owner: true,
            group_powers: 0,
            telehub_here: false,
            identifier: UserIdentifier::Resident("resident".to_owned()),
        }
    }

    fn alert(facts: &SetHomeFacts) -> &'static str {
        match set_home_step(facts) {
            SetHomeStep::Alert(text) => text,
            SetHomeStep::Write { .. } => panic!("expected an alert"),
        }
    }

    /// The write, and the identifier it carries.
    #[test]
    fn an_admitted_request_writes_the_identifier() {
        assert_eq!(
            set_home_step(&admitted()),
            SetHomeStep::Write {
                user_id: "resident".to_owned()
            }
        );
    }

    /// 2650-2654, both halves: the two refusals ahead of the chain.
    #[test]
    fn no_parcel_or_no_service_answers_the_bare_failure() {
        let mut facts = admitted();
        facts.land = false;
        assert_eq!(alert(&facts), SET_HOME_FAILED);
        let mut facts = admitted();
        facts.grid_user_service = false;
        assert_eq!(alert(&facts), SET_HOME_FAILED);
    }

    /// 2662-2673 with every alternative false: the locality read alone does not
    /// admit, and one of the five arms must.
    #[test]
    fn the_locality_read_alone_refuses() {
        let mut facts = admitted();
        facts.land_owner = false;
        assert_eq!(alert(&facts), SET_HOME_NOT_ALLOWED);
    }

    /// 2664: required, so it refuses whoever the arms would otherwise admit —
    /// the stranger on the parcel's own land, and the stranger at the telehub.
    #[test]
    fn a_stranger_is_refused_whatever_the_arms_answer() {
        for arm in [
            SetHomeFacts {
                land_owner: true,
                ..admitted()
            },
            SetHomeFacts {
                administrator: true,
                god: true,
                ..admitted()
            },
            SetHomeFacts {
                group_powers: ALLOW_SET_HOME_POWER,
                ..admitted()
            },
            SetHomeFacts {
                telehub_here: true,
                ..admitted()
            },
        ] {
            let mut facts = arm;
            facts.local_grid_user = false;
            assert_eq!(alert(&facts), SET_HOME_NOT_ALLOWED);
        }
    }

    /// Each allow of the chain on its own, with the locality read true and
    /// every other arm false: (a) the two permission arms 2666-2667, (b) the
    /// owner 2669, (c) the group power 2671 and (d) the telehub 2673.
    #[test]
    fn each_allow_admits_on_its_own() {
        /// `admitted` with every alternative arm false, so one arm carries.
        fn bare() -> SetHomeFacts {
            SetHomeFacts {
                land_owner: false,
                ..admitted()
            }
        }
        let arms = [
            (
                "administrator",
                SetHomeFacts {
                    administrator: true,
                    ..bare()
                },
            ),
            (
                "god",
                SetHomeFacts {
                    god: true,
                    ..bare()
                },
            ),
            (
                "owner",
                SetHomeFacts {
                    land_owner: true,
                    ..bare()
                },
            ),
            (
                "group power",
                SetHomeFacts {
                    group_powers: ALLOW_SET_HOME_POWER,
                    ..bare()
                },
            ),
            (
                "telehub",
                SetHomeFacts {
                    telehub_here: true,
                    ..bare()
                },
            ),
        ];
        for (name, facts) in arms {
            assert_eq!(
                set_home_step(&facts),
                SetHomeStep::Write {
                    user_id: "resident".to_owned()
                },
                "arm {name} did not admit"
            );
        }
    }

    /// 2671: the arm is a subset test, so a power carrying other bits still
    /// admits and one missing the bit does not.
    #[test]
    fn the_group_power_arm_is_a_subset_test() {
        let mut facts = admitted();
        facts.land_owner = false;
        facts.group_powers = ALLOW_SET_HOME_POWER | 1;
        assert_eq!(
            set_home_step(&facts),
            SetHomeStep::Write {
                user_id: "resident".to_owned()
            }
        );
        facts.group_powers = ALLOW_SET_HOME_POWER - 1;
        assert_eq!(alert(&facts), SET_HOME_NOT_ALLOWED);
        facts.group_powers = u64::MAX;
        assert_eq!(
            set_home_step(&facts),
            SetHomeStep::Write {
                user_id: "resident".to_owned()
            }
        );
    }

    /// 2675-2678 and 2680-2682: the two refusals after an allow, both of them
    /// the identifier read's own.
    #[test]
    fn the_identifier_answers_the_first_two_outcomes() {
        let mut facts = admitted();
        facts.identifier = UserIdentifier::Lookup;
        assert_eq!(alert(&facts), SET_HOME_LOOKUP_FAILED);
        let mut facts = admitted();
        facts.identifier = UserIdentifier::Visitor("visitor;grid;Name".to_owned());
        assert_eq!(alert(&facts), SET_HOME_HG_FAILED);
    }

    /// 2684-2692: the write's own boolean answers the last two rungs, and the
    /// failure is the same string the two refusals ahead of the chain speak.
    #[test]
    fn the_write_answers_the_last_two_outcomes() {
        assert_eq!(set_home_written(true), HOME_POSITION_SET);
        assert_eq!(set_home_written(false), SET_HOME_FAILED);
    }

    /// The five strings, verbatim, in the order the pin speaks them. The
    /// fixture's `alerts` rows are what `tools/set-home-oracle` recorded from
    /// the pinned handler at the pin, and `the_recorded_outcomes_are_the_
    /// decisions_own` below replays all seventeen of them through this
    /// function.
    #[test]
    fn the_five_strings_are_the_pins_own() {
        assert_eq!(SET_HOME_FAILED, "Set Home request failed.");
        assert_eq!(
            SET_HOME_LOOKUP_FAILED,
            "Set Home request failed. (User Lookup)"
        );
        assert_eq!(SET_HOME_HG_FAILED, "Set Home request failed. (HG visitor)");
        assert_eq!(HOME_POSITION_SET, "Home position set.");
        assert_eq!(
            SET_HOME_NOT_ALLOWED,
            "You are not allowed to set your home location in this parcel."
        );
    }

    /// The six points the chain's allow arms stand for: no arm at all, then
    /// each of the pin's five alternatives in its own order (2666, 2667, 2669,
    /// 2671, 2673).
    const ARMS: [&str; 6] = [
        "none",
        "administrator",
        "god",
        "owner",
        "group power",
        "telehub",
    ];

    /// No string in the table is dead: the five the pin speaks are the five the
    /// decision answers, so a rename or a re-order that drops one fails here
    /// rather than in a viewer. `HOME_POSITION_SET` is the write's own answer
    /// and not one of these, so the census covers it separately at the end.
    #[test]
    fn every_alert_the_decision_answers_is_a_string_the_pin_speaks() {
        assert_eq!(ARMS.len(), 6, "the chain has five alternatives");
        let identifiers = [
            UserIdentifier::Lookup,
            UserIdentifier::Visitor("v".to_owned()),
            UserIdentifier::Resident("r".to_owned()),
        ];
        let mut seen = Vec::new();
        for land in [false, true] {
            for service in [false, true] {
                for local in [false, true] {
                    for arm in 0..ARMS.len() {
                        for identifier in identifiers.iter().cloned() {
                            let facts = SetHomeFacts {
                                land,
                                grid_user_service: service,
                                local_grid_user: local,
                                administrator: arm == 1,
                                god: arm == 2,
                                land_owner: arm == 3,
                                group_powers: if arm == 4 { ALLOW_SET_HOME_POWER } else { 0 },
                                telehub_here: arm == 5,
                                identifier,
                            };
                            if let SetHomeStep::Alert(text) = set_home_step(&facts) {
                                if !seen.contains(&text) {
                                    seen.push(text);
                                }
                            }
                        }
                    }
                }
            }
        }
        seen.sort_unstable();
        let mut expected = [
            SET_HOME_FAILED,
            SET_HOME_LOOKUP_FAILED,
            SET_HOME_HG_FAILED,
            SET_HOME_NOT_ALLOWED,
        ];
        expected.sort_unstable();
        assert_eq!(seen, expected);

        // The write's own two answers are the census's other half, and neither
        // is the refusal the chain speaks: a write that fails is not a stranger
        // at the door.
        let mut written = [set_home_written(false), set_home_written(true)];
        written.sort_unstable();
        assert_eq!(written, [HOME_POSITION_SET, SET_HOME_FAILED]);
    }

    /// `LLClientView.HandleSetStartLocationRequest` (9570-9594), which runs
    /// before the handler and is not driven by the fixture: it needs a live
    /// `LLClientView` and a decoded packet (`docs/found/Q658b.md`). The four
    /// halves it has are the two axes tested independently (9577, 9581-9588),
    /// the presence gate that decides whether either runs (9579), and the
    /// axis it never touches — Z, which no branch reads.
    #[test]
    fn a_sentinel_axis_rides_the_standing_position_and_only_that_axis() {
        let standing = [100.0, 200.0, 22.0];
        // 9579 false: an agent the scene holds no presence for keeps the
        // sentinel and carries it into the handler.
        assert_eq!(
            substitute_start_location([255.5, 255.5, 0.0], None),
            [255.5, 255.5, 0.0],
            "no presence leaves the packet alone"
        );
        // 9577 with both axes on the sentinel: 9583 and 9587 each fire.
        assert_eq!(
            substitute_start_location([255.5, 255.5, 7.0], Some(standing)),
            [100.0, 200.0, 7.0],
            "both axes take the presence's position, and Z rides through"
        );
        // One axis at a time, so the two tests at 9581 and 9585 are separate.
        assert_eq!(
            substitute_start_location([255.5, 40.0, 7.0], Some(standing)),
            [100.0, 40.0, 7.0],
            "X alone"
        );
        assert_eq!(
            substitute_start_location([32.0, 255.5, 7.0], Some(standing)),
            [32.0, 200.0, 7.0],
            "Y alone"
        );
        // 9577 is exact equality on the float and not a range, and the Z axis
        // is never substituted: a parcel at 255.5 metres keeps it.
        assert_eq!(
            substitute_start_location([255.4, 255.6, 255.5], Some(standing)),
            [255.4, 255.6, 255.5],
            "the comparison is exact, and Z is not an axis"
        );
        // The sentinel is the port's own constant, so a change to it reddens
        // the packet's decoder beside this rather than only here.
        assert_eq!(START_LOCATION_SENTRY, 255.5f32);
    }

    /// The actor's uuid, which `tools/set-home-oracle/Program.cs` 55 fixes and
    /// every recorded write names.
    const AGENT: &str = "00000000-0000-4000-8000-000000000001";

    /// The pin `fixtures/set-home/observations.json` was recorded at, which is
    /// the one [REFERENCES.md](../../../../docs/REFERENCES.md) names for every
    /// row but the four physics oracles.
    const PIN10: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

    /// One recorded case as the decision's facts. Every clause cites the oracle
    /// line that produces the fact (`tools/set-home-oracle/Program.cs`) or the
    /// pin line the fact is the pin's answer of.
    fn facts_of(case: &serde_json::Value) -> SetHomeFacts {
        let input = &case["input"];
        let flag = |name: &str| input[name].as_bool().unwrap_or(false);
        let settings = input.get("settings");
        let setting = |name: &str| {
            settings
                .and_then(|value| value.get(name))
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false)
        };
        // `IsAdministrator` (PermissionsModule.cs 617-632): the estate owner
        // under `[Permissions] RegionOwnerIsGod` (622), the estate manager under
        // `RegionManagerIsGod` (625), or `IsGridAdministrator`, which is the
        // account's `UserLevel >= 200` (652, 656) under `AllowGridGods` (648) —
        // and the account the oracle answers carries the case's own level
        // (Program.cs 443, 448, 453). A region with no permissions module
        // raises `OnIsAdministrator` with no handler, and
        // `Scene.Permissions.IsAdministrator` then answers true (894).
        let administrator = input["userLevel"].as_i64().unwrap_or(0) >= 200
            || flag("noPermissionsModule")
            || (flag("actorIsEstateOwner") && setting("region_owner_is_god"))
            || (flag("actorIsEstateManager") && setting("region_manager_is_god"));
        SetHomeFacts {
            // `Position: "off"` puts the packet beyond the region, so the
            // parcel lookup at 2649 answers null (Program.cs 422-423).
            land: input["position"].as_str() == Some("on"),
            // 2650's second half: the oracle registers no grid user service at
            // all (Program.cs 304-313).
            grid_user_service: !flag("noGridUserService"),
            // 2664 over the account service's answer. "missing" is no account,
            // which refuses at 1328; every other account is admitted by the
            // pin's fresh branch (1326-1334) whatever `LocalToGrid` says, which
            // is what "nonlocal" measures.
            local_grid_user: input["account"].as_str() != Some("missing"),
            administrator,
            // `Scene.Permissions.IsGod` (883-895) is byte-identical to
            // `IsAdministrator` (911-923) at this pin and walks the same event,
            // so one fact answers both arms (docs/found/Q658b.md).
            god: administrator,
            // 2669: `LandData.OwnerID` is the actor exactly when the case says
            // so (Program.cs 365).
            land_owner: flag("actorOwnsLand"),
            // 2657: the client stub answers the case's powers to a member of the
            // parcel's group and zero otherwise (Program.cs 354), and
            // `GetMembershipData` the same (315-316). `LandHasGroup` needs no
            // clause of its own — a parcel no group owns carries `UUID.Zero`
            // (366), which the stub does not match, so it reaches this fact as
            // the zero it already is.
            group_powers: if flag("actorIsGroupMember") {
                input["powers"].as_u64().unwrap_or(0)
            } else {
                0
            },
            // 2659-2660, 2673: "here" places the telehub on the parcel and
            // "elsewhere" beyond it, so the arm is decided by the group's
            // position and not by its uuid (Program.cs 401-411).
            telehub_here: input["telehub"].as_str() == Some("here"),
            // 2675-2682. The module's own scene list emptied
            // (Program.cs 343-348) is the lookup's own failure; the account
            // whose last name begins with "@" (450-454) is the HG visitor's
            // universal identifier, and the refusal at 2682 does not carry its
            // text, so the case's display name stands for it; everyone else is
            // the bare uuid the recorded writes name.
            identifier: if flag("emptySceneList") {
                UserIdentifier::Lookup
            } else if input["account"].as_str() == Some("hg-name") {
                UserIdentifier::Visitor("Fixture.User@other.example".to_owned())
            } else {
                UserIdentifier::Resident(AGENT.to_owned())
            },
        }
    }

    /// The seventeen recorded outcomes, replayed through the decision. The
    /// expectations are the recording's: nothing here predicts an alert, and a
    /// clause of [`facts_of`] that misreads a case fails on the alert the pin
    /// actually answered rather than on a number this file wrote.
    ///
    /// The writes are compared by whom they went to and how many there were.
    /// The home region, the position and the look-at the recording carries
    /// (Program.cs 310) are the frame's and the packet's, not the decision's,
    /// and `crates/ferroan-region/src/set_home_drive.rs` sends them with the
    /// job.
    #[test]
    fn the_recorded_outcomes_are_the_decisions_own() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../fixtures/set-home/observations.json"
        ))
        .expect("the set-home fixture parses");
        assert_eq!(
            fixture["revision"].as_str(),
            Some(PIN10),
            "the recording is from the pin docs/REFERENCES.md names"
        );
        let cases = fixture["cases"]
            .as_array()
            .expect("the fixture carries cases");
        assert_eq!(cases.len(), 17, "the recording has seventeen cases");
        for case in cases {
            let name = case["input"]["name"].as_str().expect("a case name");
            let expected = &case["expected"];
            // Every case ran to the handler's own answer: a thrown exception
            // would mean the recording names an oracle gap and not the pin.
            assert!(
                expected["thrown"].is_null(),
                "{name}: the pin threw {}, which is not an outcome to match",
                expected["thrown"].as_str().unwrap_or("something")
            );

            let facts = facts_of(case);
            let mut alerts = Vec::new();
            let mut writes: Vec<String> = Vec::new();
            match set_home_step(&facts) {
                SetHomeStep::Alert(text) => alerts.push(text),
                SetHomeStep::Write { user_id } => {
                    writes.push(user_id);
                    alerts.push(set_home_written(
                        case["input"]["writeSucceeds"]
                            .as_bool()
                            .expect("the recording names whether the write answered"),
                    ));
                }
            }
            let recorded: Vec<&str> = expected["alerts"]
                .as_array()
                .unwrap_or_else(|| panic!("{name}: the recording carries alerts"))
                .iter()
                .map(|alert| alert.as_str().expect("an alert text"))
                .collect();
            assert_eq!(
                alerts, recorded,
                "{name}: the decision did not answer what the pin answered"
            );

            let written: Vec<String> = expected["writes"]
                .as_array()
                .unwrap_or_else(|| panic!("{name}: the recording carries writes"))
                .iter()
                .map(|write| {
                    write["userID"]
                        .as_str()
                        .expect("a written user id")
                        .to_owned()
                })
                .collect();
            assert_eq!(
                writes, written,
                "{name}: the write went somewhere else, or not at all"
            );
        }
    }
}
