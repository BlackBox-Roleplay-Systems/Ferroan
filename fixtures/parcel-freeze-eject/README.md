# Parcel freeze and eject observations from Pin10

`observations.json` records what the pinned
`LandManagementModule.ClientOnParcelFreezeUser`
(`Source/OpenSim.Region.CoreModules/World/Land/LandManagementModule.cs`
2553-2585), `OnEndParcelFrozen` (2586-2593) and
`ClientOnParcelEjectUser` (2595-2629 at Tranquillity
`7dbaf74dd6d4c520d31875b7e37a31fade29323a`) do and answer for 23 inputs.
`tools/parcel-freeze-eject-oracle` produces the file: a real `Scene` over a real
`RegionInfo`, the real `LandManagementModule` wired the way
`ServicesConnectorModule` wires it (`Initialise`, `AddRegion`, `RegionLoaded`),
the real `DefaultPermissionsModule` installed through the same two calls, real
`LandObject`s added through the module's own `AddLandObject`, the pin's own flat
`TerrainChannel` as the heightmap, and two recording `IClientAPI` proxies that
capture every alert the handlers send. Nothing here reimplements a decision.

Above the cases the file carries `revision`, `regionSize`, `users` (the scope,
the estate owner, the manager, the parcel owner, the stranger, the god caller,
the target and the two parcel ids), `standing` and `lastAllowed` — the same
point twice, so a reader can tell a moved avatar from a still one and see what
`Scene.cs` 6184-6190 would answer with — `console`, the commands the real
`AddRegion` path registered, and `numbers`. Each record carries the input
(`cases[].input`) and what the pin observed (`cases[].observed`). The observed
half is:

- `id`, `eject`, `caller` and `flags` echoed back, so a record says which
  handler ran without a reader going to the case list.
- `canEdit`, `isAdministratorCaller` and `isAdministratorTarget`, the three
  readings 2603 and 2608-2610 test, taken before the handler runs and recorded on
  **every** case. No case answers `canEdit` false with `isAdministratorCaller`
  true, which is the dead disjunct the port keeps: `GenericParcelOwnerPermission`
  answers true for an administrator at `PermissionsModule.cs` 1149-1150, so the
  first term is already false and the `&&` never reaches the second.
- `targetLevel` and `callerLevel`, the account levels the stand-in account
  service answers. 2562 tests the target's and nothing else, because login fills
  the `GodController` from it (`ScenePresence.cs` 1208-1218), while
  `IsAdministrator`, which 2603 and 2609 test, folds the config keys over it.
  The fixture's two god cases put the level apart from those folds, each on its
  own section: `freeze-an-estate-owner-target-is-frozen` installs
  `region_owner_is_god` and `implicit_gods` and puts an estate owner at account
  level 0 in the seat, an administrator and a god for 2398 whom 2562 freezes,
  and `freeze-a-god-target-is-refused` keeps the shipped section, which carries
  neither mode key, and puts a level-200 grid god in the seat, an administrator
  and no god for 2398, whom 2562 refuses on the level alone.
- `timersBefore` and `timersAfter`, the count in the module's private `Timers`
  dictionary (2551). A one-shot `System.Threading.Timer` exposes no due-time
  getter and reports `Interval` as -1, so the count is the only honest reading
  of whether a timer is running.
- `allowMovementBefore` and `allowMovementAfter`, the flag 2569 and 2578 write.
- `positionBefore` and `positionAfter`, and `moved`.
- `sends`, every alert in order. `alert` entries carry the text
  `SendAlertMessage` took; `agent-alert` entries carry the text and the modal
  flag `SendAgentAlertMessage` took (2592), recorded as the string the pin
  passed. The two channels are kept apart because the pin uses them differently
  and a port that merged them would pass on text alone.
- `access`, the ban rows on the parcel afterwards (2627), each as the agent, the
  flags and the expiry.
- `frozenAtTwenty` and `timerFired`, null and false in every case but the one
  that waits the pin's own timer out, which records the avatar still frozen at
  twenty seconds and the timer's entry gone by the end of the wait that
  follows. Those two readings bound the release between twenty and sixty-five
  seconds and do not measure it: thirty is 2573's number, which the `numbers`
  block below records and the replay's second reading takes.
- `thrown` and `expectThrow`, the exception text and whether the case asked for
  one. A run fails on any case carrying an exception it did not expect.

## Case design

- The region is 256 m and `Constants.LandUnit` makes its cell grid 64 across, so
  the west parcel is cells 0-31 and the east 32-63. The target stands at x 64 m,
  inside the west parcel, and the caller at (64, 64, 20). `AddLandObject` fills
  the bitmap from the cell range, so together the two parcels cover every cell
  and `GetLandObject` answers wherever either handler asks.
- The plain eject lands the target at `[128.5, 128.5, 21.95]`. The march clamps
  the target's cell to the east parcel's first column, scales by the 4 m
  `LandUnit` to (128, 128) and adds the half-cell offset `LandObject.cs` 278 and
  286 both apply; the ground leg then adds the flat terrain's height and half the
  appearance's 1.9 m avatar height (`AvatarAppearance.cs` 189), 21.95.
- No case carries a velocity, and that is a decision rather than an oversight.
  `Scene.cs` 6170-6174 negates it and marches along it only when it is longer
  than one metre, falling back to the parcel's centre direction (`LandObject.cs`
  181). In this geometry the target's cell lies below the only neighbour's `minx`
  column, so a leg pointing west refuses there (218-219), one pointing east
  clamps to that same edge (213-214) and the centre leg clamps to it too: all
  three roads walk onto the same first cell. A case carrying a velocity would be
  a second reading of one answer, and a port that ignored the velocity would
  pass it. The leg is recorded as unwitnessed in `docs/found/Q658a.md`.
- The two walks that find nothing are `banned`, which sets `UseBanList` on every
  parcel that exists and adds the target's row — `IsBannedFromLand_inner` (890-902)
  reads the access list only under that bit (892), so an entry on a parcel whose
  flags are zero bans nobody — and `East: false`, which leaves the one parcel the
  eject excludes at 2612. Both answer `GetNearestAllowedParcel` null
  (`Scene.cs` 6223-6224) and fall to the region edge.
- The height pair is `Height: 0.1`, below the ground the terrain gives, against
  `Height: 30`, above it, so `GetPositionAtAvatarHeightOrGroundHeight` (6289-6302)
  has both of its branches recorded.
- `twice` sends the packet a second time inside the window. 2574 adds the
  target's key to a dictionary the first call filled, so the second throws
  `ArgumentException`, the four alerts of 2570-2571 stand twice, and the timer
  armed at 2573 is left orphaned — [TB435](../../docs/tranquillity-bugs/tb435-a-second-parcel-freeze-throws-on-the-timer-key.md).
- `endTimer` runs the private `OnEndParcelFrozen` by reflection; `waitForTimer`
  sleeps twenty seconds for its early reading instead and then polls up to
  forty-five for the entry to go, so the release it witnesses is bounded
  between those two readings and not measured. That wait ends on the callback's
  worn-off alert reaching the target's own client and not on its dictionary
  entry going, which 2589 does before 2591 and 2592 run, so the record below
  cannot be captured between them; running out of the wait fails the run.
- Every case carries the `settings` section it was installed with, the record's
  own defaults resolved into it, so the replay folds the same `[Startup]` and
  `[Permissions]` keys the permissions module and the `GodController` read. One
  case overrides the section: `freeze-an-estate-owner-target-is-frozen` puts the
  estate owner in the target's seat with `region_owner_is_god` and `implicit_gods`
  on, which makes them an administrator for 2603 and a god for 2398 while their
  account level stays 0 and 2562 freezes them.

## Reproduce

```sh
FERROAN_REF=<the reference checkouts root> cargo xtask parcel-freeze-eject generate
FERROAN_REF=<the reference checkouts root> cargo xtask parcel-freeze-eject verify
```

`verify` rebuilds the observations and compares the file byte for byte. The
build needs the task-owned clone at
`.scratch/oracle-sources/OpenSim-Tranquillity` deepened past depth 1: the
shared reference is a depth-1 clone and Nerdbank.GitVersioning fails with
"Shallow clone lacks the objects required to calculate version height"
(`docs/found/Q341.md` records the repair). The revision in the file must be the
Pin10 row of `docs/REFERENCES.md`.

The scene tests replay the file: `cargo test -p ferroan-scene
parcel_freeze_eject` runs `every_freeze_and_eject_case_matches_the_pin` over
every case, comparing the three readings the oracle takes before the handler
runs, the timer count, the movement flag, the position, the alerts and their
channel, the access list and the recorded exception, and checks `numbers`'
`landEjectAndFreeze` against `LAND_EJECT_AND_FREEZE`.
`the_level_and_the_two_folds_disagree_in_both_directions` reads the account level
and the two folds back off the rules that world installs, on the estate-owner and
grid-god cases, so a gate reading either fold reddens there and above. The timer's ends are driven over a real presence
and a real movement half — `a_frozen_avatar_does_not_move_and_moves_when_the_timer_ends`,
`a_frozen_avatar_that_logs_out_leaves_no_timer` and
`a_frozen_avatar_that_sits_or_goes_away_leaves_no_timer` — the ban bound's
refusal side, which no recorded case reaches, is one parcel filled to its cap
by hand in `the_ban_bound_refuses_the_row_past_the_cap_and_leaves_the_move`,
and `circuit_tests::the_parcel_freeze_and_eject_packets_forward` forwards both
packets and drops a mismatched session at the generic check. Neither recorded
datagram can show which field the target is read from — all three of their UUID
cells carry one fill, which is also the circuit's agent and session — so
`circuit_tests::the_parcel_freeze_and_eject_target_is_the_packets_own_id`
forwards hand-built packets whose target is a third id and reads it back.
