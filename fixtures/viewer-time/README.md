# Viewer-time observations from Pin10

`walk.json` records what the pinned `EnvironmentModule`
(`Source/OpenSim.Region.CoreModules/World/LightShare/EnvironmentModule.cs`
916-984, with `GetDayFractionTime` 1013-1018 and the two `GetEnvironment`
overloads 987-994 and 997-1004, at Tranquillity
`7dbaf74dd6d4c520d31875b7e37a31fade29323a`) sends and queues over seven rigs
and fifteen steps: 23 packets, one refresh event and 58 per-viewer readings.
`tools/viewer-time-oracle` produces the file and [the oracle's
README](../../tools/viewer-time-oracle/README.md) carries the harness.
`cargo xtask viewer-time verify` re-runs the seven rigs and requires the same
file apart from the fields a clock carries. It is run by hand, as
`tools/environment-module-oracle`'s is, and neither is part of `cargo xtask
check`.

There is **no `digest.txt`** beside this file, and the reason is the record and
not an oversight. Four of the recorded numbers are readings off a clock that no
two runs agree on: `usec_since_start`, the packet's first field, which
`SendViewerTime` reads per call (`LLClientView.cs` 3354); `framets_before` and
`framets_after`, the gate's own two readings of `Util.GetTimeStamp`
(`Util.cs` 3678-3681), which on .NET are seconds since the machine booted; and
`day_offset`, which the rig solves against the seconds read at that moment so
the quotient at 1016 lands on the case's target. `verify` therefore drops
exactly those — `day_offset` per viewer, the two `framets` per step, and
`usec_since_start` and `bytes_hex` per sent packet — and compares everything
else exactly, `sun_phase` and `sun_phase_bits` included, together with a
per-rig packet count. `verify` is this fixture's reproducibility witness and a
digest would restate what it already proves. The one byte comparison the
recording does make is the `wire` section, which pins `usec_since_start` to
zero so what it carries repeats.

The head carries the `revision`, the `region_id`
(`11111111-1111-1111-1111-111111111111`), the `module` the recording came out
of, `gate_seconds` 2.5 and `frozen_day_length` 2147483647 — the last two so a
reader knows why the cases' targets are the floats they are. Each rig carries
what its scene holds (`estate_override`, `land_objects`, `region_environment`,
`default_preset`, `viewer_cache`, `clients`, `presences`), its `viewers`, its
`steps` and its `wire`. Each step carries the instruction it gave the gate
(`raised`, `framets_delta`, `enabled`), what came of it (`sent`, `refresh`,
`logs`, `thrown`) and the per-viewer reading: `source`, which of the pin's four
environment answers the rig got back by reference equality, and
`day_fraction_before` / `day_fraction_after` / `frozen`, the pair
`Program.cs` 988-1007 requires to be the same float around every step.

## Case design

- **`branches` fixes the remap's four arms, the advanced form and the gate's
  five states.** Seven viewers at targets 0.10, 0.25, 0.30, 0.50, 0.70, 0.90
  and 0.50 again with `Handshake = 0x8000`, each on its own cell 128 m apart so
  the cell keys differ: the region's and the module's environments are one
  object for a whole region, so a per-viewer fraction can only arrive through
  997-1004's land answer. The names are the arms and not the fractions —
  `low` (0.10) and `quarter` (0.25) take 970-971's `dayFrac += 1.5f`, the
  second at the branch's own `<=` boundary; `high` (0.90) takes 972-973's
  `+= 0.5f`; `third` (0.50) and `upper-third` (0.70) take 974-975's
  `3f * dayFrac - 1f`; `fourth` (0.30) takes 976-977's `3f * dayFrac + 1f`,
  the arm 974's `>= 0.333333f` leaves; and `advanced` (0.50) never reaches the
  remap, 964's `0x8000` test sending `dayFrac * Utils.TWO_PI` at 966. The
  recorded phases are 5.0265484, 5.4977875, 5.9690266, 1.5707964, 3.4557517,
  4.3982296 and 3.1415927 — six legacy and one advanced, the last the only one
  whose phase is not the product of a remap and π. The five steps set `m_framets` to
  `now - delta` for delta 3.0, 0.0, 2.4, 2.6 and then leave it alone, so the
  gate is open, shut, shut under its own literal, open again and shut on the
  spot; 2.4 and 2.6 are the two cases either side of 934's `< 2.5` because the
  boundary itself is not witnessable with a set clock, 933 re-reading
  `Util.GetTimeStamp`.
- **`skips` fixes who the walk reaches.** Five presences on one cell: `root`,
  `deleted`, `in-transit`, `npc` and `child`. 950's three tests take the second,
  third and fourth, and `ForEachRootScenePresence` (`SceneGraph.cs` 1449-1466)
  takes the child at 1454 before its delegate runs — `deleted` is dropped by
  both. One packet is recorded and it is `root`'s. All five carry
  `source: default` and the frozen 0.68, because the rig reads
  `GetDayFractionTime` for every admitted viewer whatever the walk does with
  it, so the record says the skip is the pin's and not the rig's.
- **`lookup-land` and `lookup-region` fix which environment answers.**
  `cell` (0.42) stands on a cell whose `LandData` carries an environment and
  answers `land`, phase 0.81681406; `bare-cell` stands on one that carries none,
  so 1000's test fails and 1003 reaches the region's — null in this rig — and
  then the module's default, answering `default` and 3.2672563;
  `own` carries `sp.Environment` (0.40), which 954's test takes before either,
  answering `presence` and 0.6283187. `lookup-region` is the fourth arm alone:
  a region environment is set after the load and the module's default is *not*
  preset, so a viewer with no target answers `region` at 2.0420356 and the case
  cannot be read as the default's answer by accident.
- **`no-viewer-cache` fixes the caps word's base as a mask and not a copy.**
  With `viewer_cache` off, `GetViewerCaps` (`LLClientView.cs` 13746-13753)
  answers `(flags & 4) | 2` instead of the handshake flags, which masks
  `0x8000` away: `advanced-masked` carries the bit and still receives the
  legacy form's 1.5707964, while `legacy` (0.70) receives 3.4557517. The two
  stand on two cells so the two packets carry two fractions and the masked one
  cannot be mistaken for the legacy arm's answer.
- **`entry` fixes the parcel-entry handler's three returns and its one event.**
  Four viewers — `legacy`, `advanced` (`0x8000`), `npc` and `own` (carrying
  `sp.Environment`) — and two steps raising the trigger for each. With
  `EstateSettings.AllowEnvironmentOverride` off, 921 returns and nothing is
  raised for anybody; with it on, 918 takes the NPC and the viewer with its own
  environment, 926 takes the advanced one, and only `legacy` is left for 928,
  which queues `WindlightRefreshEvent(1, agentId)` on the viewer's own queue —
  recorded as `{"interpolate": 1, "viewer": "legacy", "agent": …}`. The handler
  sends no packet on either arm, so this rig's `wire` is honestly empty and the
  oracle's guard on an empty `wire` is what would otherwise hide a walk that
  silently reached nobody.
- **`reset` records that the pin's clock reset is a pair, and what the pair
  buys.** `preset` sets the clock 100 s back so the gate is open and sends;
  `closed` sets it to `now` and sends nothing; `reset-on-load` runs
  `RegionLoaded` again, which writes `m_framets = 0` at 205 and then calls
  `UpdateEnvTime` inline at 206, so the reset fires the delivery on the spot
  and records one packet; `after-reset` leaves the clock where the reset set it
  and is therefore shut. The rig attaches its client before the load step, so
  this is the attached case and not the empty one: the pin's 206 consumes the
  205 reset, and a port that writes the reset and wires neither half of the
  pair hands an already-attached viewer its first packet a frame later and a
  viewer attaching within 2.5 s of the load one up to 2.5 s early. Ferroan
  repairs neither half; [docs/found/Q569e.md](../../docs/found/Q569e.md)
  records why, and Q569c's own replay asserts the half the repair would break.
- Every recorded id is one a reader can check without a lookup table. The
  region id is all ones; each agent is an FNV-1a hash of the viewer's name
  behind a fixed `569e0000-0000-4000-8000-` prefix, so the five names two rigs
  share — `root`, `legacy`, `advanced`, `npc`, `own` — record the same id twice
  and the row's marker is on the face of it. That is why `verify` keeps the
  agent ids while dropping the four clock fields.

## Who reads the file

- `ferroan-scene`'s `frame::tests::viewer_time_replay` holds all sixteen tests
  that read it, and the file's head is checked before any of them believes a
  number: `the_recording_is_the_pinned_module_at_the_size_it_claims` pins the
  revision, the module the recording came out of, the region id, the gate
  literal against `viewer_time::GATE_SECONDS`, the frozen day length and the
  six counts the census lives in — seven rigs by name, fifteen steps,
  twenty-three packets, fifteen wire rows, fifty-eight viewer steps and eleven
  distinct phases — so a fixture regenerated from another pin, or truncated,
  fails there rather than silently weakening the other fifteen.
- The gate, the walk's filter and the two phase forms are
  `the_two_and_a_half_second_gate_opens_only_past_its_own_literal`,
  `the_walk_reaches_only_the_presence_that_is_root_live_and_not_an_npc` — which
  names each of the four unreachable presences with the line that skips it,
  `IsDeleted` / `IsInTransit` / `IsNPC` at 950 and the child filter at
  `SceneGraph.cs` 1454 — and
  `every_walked_viewer_gets_the_phase_its_fraction_and_word_predict`, which
  re-derives every packet's phase from the recorded fraction and caps word
  rather than from the recorded phase and accounts for every packet the step
  recorded.
- The packet and its bytes are `the_packet_carries_the_six_fields_and_the_three_legacy_constants`,
  `the_bytes_the_pin_recorded_are_the_bytes_ferroan_builds` — Ferroan's own
  `build_packet` output against the `wire` section's `bytes_hex`, compared from
  byte 6 because `ToBytes` carries a 6-byte transport header the pin sets by
  hand at 3362-3363 over a template that marks the message `Trusted Unencoded`,
  and byte 0's `ZEROCODED` is the one bit that differs — and
  `all_four_remap_branches_and_the_advanced_form_are_witnessed`, which fails
  unless all five arms appear in the recording.
- The three lookup sources, the masked word and the two structural gaps are
  `the_three_lookup_sources_each_answer_their_own_environment` — which compares
  the three phases as a multiset and not in the order the pin walked them,
  because the recording's packet order is the scene graph's entity order and
  Ferroan's `viewer_order` is its own, while still witnessing the rig's order
  through the per-viewer rows —
  `the_viewer_cache_off_rig_masks_the_advanced_word_to_the_legacy_form`,
  `the_presence_s_own_environment_is_a_measured_gap_not_a_silent_one`, which
  requires every step carrying a presence leg to carry a preset leg to compare
  it against, forbids that leg's fraction from equalling any preset's in the
  same step, requires it to have been walked, and fixes the count at exactly
  three legs across the whole recording — and
  `the_parcel_entry_handler_queues_the_refresh_only_where_the_pin_queues_it`.
  `a_region_load_resets_the_gate_and_fires_the_delivery_on_the_spot` reads the
  `reset` rig's four steps.
- The other four of the sixteen run the production doors rather than the
  arithmetic, and witness reach and refusal and not bytes:
  `the_gate_is_run_and_answers_every_clock_the_recording_left` feeds
  `EnvironmentModule::advance_framets` the ten steps that left a `framets_delta`
  and ran no handler, taking both halves of the answer from the step — the boolean
  against its own delta, the clock against whether 937 wrote — and closing with the
  property both resets need;
  `the_tick_returns_where_the_pin_returns_and_sends_where_it_sends` drives
  `Scene::update_env_time` through the hoist, the no-wiring and no-module returns,
  the closed gate, an open gate over a module that has not loaded and an open gate
  over a cell, seating `legacy` on an open circuit and the rig's handshake of 0,
  `advanced` on the rig's `0x8000` with its circuit closed — which is what makes its
  silence a witness of the circuit and not of the phase form — and `skips`'s `child`
  on a presence the body marks a child; and
  `the_parcel_entry_handler_queues_the_event_the_entry_rig_recorded` runs
  `Scene::avatar_entering_new_parcel` over all four presences the `entry` rig names
  against both of its recorded steps, installing each step's own estate value; and
  `the_parcel_crossing_reaches_the_handler_through_the_wiring` seats both seatable
  viewers on a region split by a parcel line at x = 128 and walks each 64 m west, so
  the handler is reached through `frame.rs` 35426 — the only wiring from a crossing
  to it, and the pin's `TriggerAvatarEnteringNewParcel` at `LandManagementModule.cs` 550 — rather than called, against each step's own `refresh` list. The
  packet's content is already compared against the recording's bytes by the twelve
  above, so re-deriving it here would only add a second copy of the same
  expectation. What none of the sixteen runs is the tick's own call site at
  `frame/run.rs` 754, which needs a frame loop a hand-built scene does not have,
  and 950's `IsDeleted` and `IsInTransit`, for which this frame holds no state.