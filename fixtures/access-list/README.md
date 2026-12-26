# Parcel access and ban lists

`observations.json` is the output of [the access-list oracle](../../tools/access-list-oracle/README.md) at pin `7dbaf74dd6d4c520d31875b7e37a31fade29323a` (Pin10). It carries four recording sets: 44 access and ban list behaviour cases, 30 parcel pass cases (Q712's `buy_pass` section), 50 ban-enforcement rows and 5 wire packets. Each access case builds a fresh `Scene`, a `LandObject` over a `LandData` seeded with the case's access rows, the real `LandManagementModule` and (unless the case drops it) the real `DefaultPermissionsModule`, and drives `ClientOnParcelAccessListRequest` and `ClientOnParcelAccessListUpdateRequest` (`LandManagementModule.cs` 672–681, 683–730) — the path the viewer's packets 215 and 217 take. Each enforcement row builds a region of its own and drives the module's ban-side entry points over a real `ScenePresence`; see [the 50 enforcement rows](#the-50-enforcement-rows). Nothing in the oracle reimplements a decision; the recording captures what the pin's own code answered and stored.

The users map names the ids the cases act with: the estate owner, the estate manager, the parcel's owner, a stranger, the parcel's group, the row agents `agentA`–`agentH`, `banned`, an NPC's owner (`npcOwner`), the NPC itself (`npc`) and the nil `zero`. Expiry offsets are recorded relative to the seed instant (`expiresOffset`), never absolute: `null` is the absolute 0, the never-expiring row (`LandObject.cs` 1085), and every positive offset is at least +60 seconds so no second-boundary drift between the seed instant and the reply's `now` can move a row across the keep rule. The boundary rows use offset 0 — they expire **at** the seed instant and are excluded by `expires > now` at any drift, which is what makes them a deterministic discriminator for `>` against `>=`.

## The 44 cases

The ten request cases (`both-lists`, `empty-lists`, `only-access`, `only-ban`, `expired-only`, `stored-order`, `unknown-parcel`, `request-flags-ignored`, `far-future`, `experience-rows-not-sent`) fix what `SendAccessList` (1075–1113) answers: the two replies in bucket order with the stored order inside each bucket, the keep rule's three branches, the empty bucket's one zero entry, the missing parcel's silence, the request's own flags and sequence never reaching an answer (asked with 0x1B and sequence 42), a far-future expiry kept, and the stored experience rows' silence — the pin buckets the flags-8 and flags-0x10 rows into the allowed and blocked lists and sends neither (1091–1094), so never-expiring rows of those flags come back in no bucket (`experience-rows-not-sent`, Q662).

The thirty-four update cases fix `ClientOnParcelAccessListUpdateRequest` and `UpdateAccessList` (1115–1172): the two Use flags turning on per stored word (`access-update-turns-on-use-flag`, `ban-update-turns-on-use-flag`), the combined word storing under the mask (`combined-flags-store-masked-word`: flags 3, block flags 1 and 2, rows stored under 3), the lone zero agent's delete-all on both sides (`clear-all-access`, `clear-all-ban`), the mask gate's three shapes (`mask-gate-zero`, `mask-gate-outside`, `mask-mixed-5`), the `TaxFree` estate keeping the stored list (`tax-free-keeps-stored`), the permission fold (`stranger-refused`, `estate-manager-refused`, `admin-stores`, the three `group-member-*` cases, `stranger-no-permissions-module-stores`), the transaction cache's five shapes (`transaction-append`, `transaction-new-id-clears`, `transaction-per-flags` — three steps across two flags words —, `clear-all-removes-transaction`, `zero-agent-row-within-transaction`), the ban update keeping the access rows (`ban-update-keeps-access-bit`), and the experience bits (Q662): the two owner cases storing them under their own word (`experience-allow-stores`, `experience-block-stores`), the powers the row names — a member of the group-owned parcel's group holding `LandManageAllowed` only stores the flag-8 entry and is refused the `0x10` one, the banned-power member is the mirror, the stranger is refused the allow bit (`experience-allow-member-allowed-power`, `experience-allow-member-block-power`, `experience-block-member-banned-power`, `experience-block-member-allowed-power`, `experience-allow-stranger-refused`), the mixed word 9 asking one power twice and storing under 9 with `UseAccessList` on while the block's own flag (8) never reaches the row (`experience-mixed-9-allowed-power`), the 0x18 pair asking both powers at once under `IsGroupMember`'s `(held & powers) == powers` fold (`PermissionsModule.cs` 539) — allowed-only refused, both-powers stored (`experience-mixed-18-allowed-only-refused`, `experience-mixed-18-both-powers-stores`) — the flag-8 delete-all taking the flag-8 row and leaving the `0x10` row and both Use bits standing (`clear-all-experience`), and the first packet's clear masking by flags: the mixed word 9 goes under an 8 clear (9 & 8 is 8) while the access and block rows stand (`experience-transaction-clear-masks`).

Each step records the flags word, the stored rows (agent, offset, flags), whether `UpdateLandObject` swapped the land object and how many `OnLandObjectAdded` events fired — the pin's trigger pair (252–275, `EventManager.cs` 2057–2060), one per store and none per refusal.

## The 30 pass cases

Q712's `buy_pass` section records `ClientParcelBuyPass` (`LandManagementModule.cs` 556–669) at the same pin: the silent refusals (`pass-hours-zero`, `owner-refused`, `tax-free-refused`, `use-pass-list-unset`, `unknown-parcel`), the gate order the three silent-before-alert cases fix (`owner-group-owned-silent`, `tax-free-group-owned-silent`, `tax-free-already-silent`), the group-owned alert with the pin's own `suported` spelling (`group-owned-alert`), the never-expiring row's refusal (`already-has-access`), the six quarter-rule cases (the hours, minutes and seconds forms — `quarter-hours`, `quarter-hours-repeating`, `quarter-minutes`, `quarter-minutes-boundary-over`, `quarter-seconds` — and the boundary grant, `quarter-boundary-equal-grants`), the flags-equality find (`both-row-not-access`, `ban-row-not-access`), the expiry arithmetic (`fractional-pass-hours-expires`, `accumulate-remaining` with the remainder joining and the stored order moving the granted row to the end, `expired-row-no-accumulate`), the price-zero grants (`price-zero-grants`, `price-zero-no-module`), the money path's shapes (`priced-shipped-moves-money`, `not-covered-alert`, `move-failed-alert`) and the priced grant with no module — section 5's question 17's decided shape (`priced-no-module-grants`, `disabled-module-grants`) — and the description's formats (`priced-shipped-fractional-description`, `description-tie`, the pin's unclosed quote after the region name carried verbatim).

Each case drives the real module over a real `Scene` with a `LandObject` whose `LandData` carries the case's pass fields, and the seeds go through `parcel.LandData`: the `LandObject` constructor copies the `LandData` handed in (`LandObject.cs` 325, `LandData.Copy` at `LandData.cs` 761 deep-copying every entry at 811–820), and the handler's lookup reads the copy. The call runs under `Util.FireAndForgetMethod.RegressionTest` — the pin's own regression hook (`Util.cs` 192–194, 3379–3388, 3435–3437) — so the money delegate runs synchronously on the calling thread and the recorder sees the calls before the observation reads; and the whole call retries until the instant after it equals the instant before it (at most 100 attempts), which proves the handler's own clock reading (599) equals the recorded `t1` every offset reads from. The `MoneyProbe` in front of the real `SampleMoneyModule` delegates in the `shipped` mode (the module is never `Initialise`d — its stubs read no config) and answers the false the pin's code must handle in the `not-covered` and `move-failed` modes; `disabled-module` initialises the real module under `[Economy] EconomyModule=None`, so `AddRegion`'s guard registers nothing and the handler finds no module. Each record carries the alerts with the pin's modal flag, the money calls with the transaction type and the description text, the stored list (offsets relative to `t1`, the never-expiring row as `null`), the registration, the balance and the land-updated event count.

## The 50 enforcement rows

Q653 (P5.4c) records the behaviours the ban and access enforcement row closes on: the three alerts, the forced position, the height gate, the god and exemption rules, the owned-NPC judgement Q798 moved onto this row, the nearest-allowed-position walk and one ban-line or restricted-line properties packet. Each row builds its own region through `SceneHelpers.SetupScene` and overwrites the PinHead island `LoadWorldMap` (`Scene.cs` 2320–2382) generated with a flat `TerrainChannel` at 20 m, because the enforcement ceiling is `GetGroundHeight` plus `BanLineSafeHeight` (`LandManagementModule.cs` 361–368) and a region whose ground is zero would answer every height-gated number 20 m out. The module's three `[LandManagement]` keys are set through the pin's own ini read (143–148), so `DisableParcelBans` also forces the show flag off through the fold at 147–148, and the row records both flags it read back out.

The presence is a real one: `SceneHelpers.AddScenePresence` for a served agent, or `NPCModule.CreateNPC`'s sequence with the pin's `TestClient` as the `IClientAPI` for an NPC row. It lands at the harness client's own default position — x = 128 m — and the case then moves it to its own coordinates, so the arrival stamp the entry leg's re-check (459–464) reads is the harness's and not the parcel under the avatar. That is deliberate and the rows depend on it: in the two-band cases the stamp names the east parcel while the avatar stands in the west, which is what opens and what closes the entry leg.

The bands are built clean — `LandData`'s own default flags and no rows — added through `module.AddLandObject`, and only then seeded with the case's flags, owner, group and rows. The order is forced: `Scene.NewUserConnection` runs `TestLandRestrictions` (`Scene.cs` 4593–4638) before it adds the presence and refuses a login over a parcel that bans or restricts the avatar with no allowed parcel to move them to, so a case whose own parcel bans its own avatar could never be landed in one step.

A row drives one or more of five entry points and records what each answered:

| drive | pin's call | what the row reads |
| --- | --- | --- |
| `enforce` | `EnforceBans(GetLandObject(x, y), avatar)` (358–432) | the `bool` it returns, the alerts, the position, the velocity, `lastKnownAllowedPosition`, the forced set |
| `judge` | `IsBannedFromLand`, `IsRestrictedFromLand`, `IsEitherBannedOrRestricted` | the three answers |
| `line` | `SendOutNearestBanLine(proxy)` (469–489) | the eight arguments `SendLandProperties` passes (`LandObject.cs` 521–525) |
| `movement` | `EventManagerOnClientMovement(avatar)` (536–554) | as `enforce`, plus the entry leg's `SendLandUpdate` |
| `significant` | `EventManagerOnSignificantClientMovement(avatar)` (523–530) | as `line`, on the presence's own client |
| `tick` | the pair `CheckForSignificantMovement` fires (4736–4756) | both, in that order |

The thirteen case groups are all driven: the restricted alert and the lift to `h + 4`; the ban with forceful bans on and with them off, both halves of the forced-set test (387–391); above the safe height, cleared and not enforced, at the config's own `BanLineSafeHeight` and not at a constant; a god, exempt and neither alerted nor moved; the parcel owner, the estate owner, the estate manager and a `TaxFree` estate, each exempt before any list is read; an expired access row and an expired ban row against a live one and `Expires == 0`, plus the first row deciding (982–983); the owned-NPC judgement in all seven shapes (955–974); a deep ban whose last allowed position is inside the banned parcel, one outside it, one with no allowed parcel at all and one with a reverse velocity to walk along (6156–6201); one ban-line, one restricted-line and one both-flags properties packet; the two lines-off gates, `TaxFree` and the show flag (528); and Q704's (P5.12d) seven — the three `[LandManagement]` keys completed to the full 2×2×2 on the significant drive, the fold's (147–148) five remaining cells among them, and the kept-as-read `BanLineSafeHeight` (146) below and above the dead setter's (20, 5000] range.

Two sentences of the row's scope are falsified at the pin and recorded as the pin answers them. The teleport-home leg (412–416) is dead code — `GetNearestAllowedPosition` returns a non-nullable `Vector3` at both its definitions — so every forced row records the walk's answer and never a teleport home (TB401). And `Scene.Permissions.IsGod` (883–895) and `IsAdministrator` (911–923) are the same fold over `OnIsAdministrator`, so a god is exempt at `IsBannedFromLand` and `IsRestrictedFromLand` and never reaches the god test at 436; the god row records no alert and no move. `docs/found/Q653.md` carries both.

Each row's `parcels` entry records the two bands the pin ended up holding — local id, global id, owner, group, flags and the access rows — and `expiresOffset` follows the same convention as the behaviour cases: offsets from the one seed instant the row writes onto both bands, so a second run is byte-identical and `verify` passes twice on the same tree.

## The 5 wire packets

`wire-access-empty`, `wire-ban-empty`, `wire-access-filled`, `wire-ban-filled` and `wire-many-entries` build the reply packet the way `SendLandAccessListData` (`LLClientView.cs` 6895–6920) does — the viewer's own agent id, sequence 0, the bucket's flag on the packet and on every block including a zero entry's — and record the assembly's own bytes: `plain` is `ToBytes()` before the coder, `zero` is `Helpers.ZeroEncode` of the packet. The circuit test compares Ferroan's encoded datagram against `zero` byte for byte.

## Reproduce

```sh
FERROAN_REF=<the reference checkouts root> cargo xtask access-list generate
FERROAN_REF=<the reference checkouts root> cargo xtask access-list verify
```

`verify` rebuilds the observations and compares the file byte for byte. The
build needs the task-owned clone at
`.scratch/oracle-sources/OpenSim-Tranquillity` deepened past depth 1: the
shared reference is a depth-1 clone and Nerdbank.GitVersioning fails with
"Shallow clone lacks the objects required to calculate version height"
(`docs/found/Q341.md` records the repair; deepening from a sibling lane's
already-deepened clone is what worked here —
`git fetch --deepen=40000 <that clone>` inside this clone). The revision in
the file must be the Pin10 row of `docs/REFERENCES.md`.

The scene replay is `cargo test -p ferroan-scene parcels::access` (every case
through `list_replies`, `update_gate`, `required_powers` and
`update_access_list`) and `cargo test -p ferroan-scene parcels::buy_pass`
(every pass case through `buy_pass_step`, `money_step_outcome` and the
grant's store); the frame and circuit tests named in
[docs/found/Q651.md](../../docs/found/Q651.md) and
[docs/found/Q712.md](../../docs/found/Q712.md) drive the real dispatcher and
compare the reply bytes, and `frame::tests::buy_parcel_pass_replay` drives
all but the two failure-recorder pass cases through the dispatcher and the
frame's own post.

The enforcement rows replay through
`cargo test -p ferroan-scene frame::tests::ban_enforcement_replay`, which reads
the `enforcement` set back and asks `Scene::ban_enforcement_movement` and the
three judgement functions the same questions; `frame::tests::ban_enforcement`
carries the row's own hand-built cases beside it. The two are not the same
check: the hand-built cases drive the port's shapes and the replay drives the
fixture, so a port that drifts from the pin reddens in one or the other.
