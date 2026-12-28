# Land-restriction fixture

The land rule's evidence: what the pin's `Scene.TestLandRestrictions`
(`Scene.cs` 4593-4647) answers for twenty-one direct calls and what the
`ScenePresence.LocalTeleport` (1909-2000) that calls it at 1940-1941 does to a
seated presence for five more, at Pin10, over parcels seeded through the pin's
own `LandManagementModule`.
[tools/land-restriction-oracle](../../tools/land-restriction-oracle/README.md)
records it and `cargo xtask land-restriction verify` holds it against the pin —
a rebuild and a re-run of all twenty-six cases, compared byte for byte with the
committed file after a CRLF normalisation — so a pin move fails until someone
re-runs `generate` and confirms the figures still match.

`land-restriction.txt` carries twenty-six rows — 21 `rule` rows and 5 `door`
rows — of 17 space-separated fields, both kinds in one order:

```
kind name god in_x in_y allowed reason flags look_x look_y look_z start_x start_y start_z end_x end_y end_z
```

`kind` is `rule` or `door`. A `rule` row calls
`Scene.TestLandRestrictions(agentID, out reason, ref posX, ref posY)` directly:
`allowed` is its return, `end_x`/`end_y` are the two `ref` parameters after it,
and `reason` is the hex of the UTF-8 bytes of its `out`, `-` where the reason is
empty. 4605 and 4645 both leave the reason empty, so an admission and the
no-parcel refusal carry the same `-` and it is `allowed` that tells them apart.
The eight fields `flags look_x look_y look_z start_x start_y start_z end_z` are
`-` on every `rule` row: the rule reads and writes none of the eight, and its own
signature has no height parameter at all. A `door` row seats a presence with a
real `TestClient`, puts it on `start_x`/`start_y`/`start_z` and calls
`LocalTeleport(in_x, in_y, 40, zero, look, flags)`. `flags` is the
`tpflags` the pin's own `SendLocalTeleport` (1988) received, in decimal, or `-`
where no packet went out; `look_x`/`look_y`/`look_z` are the look vector 1988
sent, which 1966-1973 may have replaced before sending it, or three dashes where
no packet went out. `allowed` and `reason` are `-` on every `door` row, because
`LocalTeleport` takes the reason in a discarded `out` at 1940 and records nothing
of the rule's answer — the `rule` row beside each door row carries the same
configuration's. `start_x`/`start_y`/`start_z` and
`end_x`/`end_y`/`end_z` are the avatar's position before and after the call, all
three components each, read off `OffsetPosition` (`m_pos`, 856-858). The height
is the figure the two legs part company on: 1941 returns before any write, so the
one refused row keeps its seat's `2`, and an admitted row carries what
1949-1953 left in it, which on these four is the request's own `40`. The limit
that raises it — the flat ground at 20 m plus half the avatar's height plus a
tenth — is below 40 on all four, so 1953's `<` leaves them alone and **no row in
this fixture witnesses the raise**; the script-oracle's `crossing` section asks
5 m over the same ground and its recording is the raised figure. `door-refused`
is the one row whose
request is not over its seat, `(60, 140, 40)` from `(50, 128, 2)`, so those six
figures also refuse a handler that wrote the requested position and suppressed
the packet. Floats are the round-trippable `R` format. The header names the
revision the rows ran at.

**The narrowing is the subject of the first six rows and `end_*` is where it
shows.** A position outside the region is narrowed to `0` and to
`RegionSizeX - 0.5f` — 255.5 on this region — and the narrowed value goes back to
the caller through the two `ref` parameters **even when the call is refused**,
because 4595-4603 runs before the judgement and 4611 and 4637 both return without
touching them again. That is why `flags`, `look_*`, `start_*` are dashes and
`end_x`/`end_y` are not: the rule's whole output is a boolean, a sentence and two
numbers, and a port that narrowed into a local and returned the caller's own
figures would answer the input on every one of these rows.

The twenty-one rule rows, and what each pins:

| row | in | allowed | end | what it pins |
| --- | --- | --- | --- | --- |
| `clamp-low-x` | -50 128 | 1 | 0 128 | 4595-4596: a negative X is put at 0 |
| `clamp-high-x` | 300 128 | 1 | **255.5** 128 | 4598-4599: `RegionSizeX - 0.5f`, the rule's own half-metre inset |
| `clamp-low-y` | 128 -50 | 1 | 128 0 | 4600-4601, the same pair on Y |
| `clamp-high-y` | 128 300 | 1 | 128 **255.5** | 4602-4603 |
| `clamp-band-kept` | 255.7 128 | 1 | **255.7** 128 | 4598 tests `>= RegionSizeX` and not `>= RegionSizeX - 0.5`, so the half-metre band between the two stands |
| `clamp-then-refuse` | -50 128 | 0 | **0** 128 | the narrowing goes back on a refusal: 4611 and 4637 return without touching the `ref` parameters again |
| `god-banned` | 50 128 | 1 | 50 128 | 4606-4607 lets a god through before the parcel is looked at, so a god over a banned parcel is admitted and unmoved |
| `god-no-parcel` | 50 128 | 1 | 50 128 | and the god leg precedes the null-land check at 4609-4611 too |
| `no-parcel` | 50 128 | 0 | 50 128 | no parcels at all: the module answers null at 1041-1042 and the rule refuses with the reason 4605 left — empty, so neither sentence |
| `banned-neighbour` | 50 128 | 1 | **100.5 128.5** | west bans and the two bands east admit, so the ranking (6216-6248) picks the nearer centre and the march (179-318) moves the agent onto it — **the call succeeds** |
| `banned-neighbour-ranks-by-distance` | 150 128 | 1 | **200.5 128.5** | the same ranking from the other side: the east centre is nearer than the west's, so the move goes east. A port that ranked in band order, or that took the first parcel that admitted, moves west |
| `banned-no-neighbour` | 50 128 | 0 | 50 128 | every parcel bans the agent, the ranking answers null (6231-6245) and the call refuses with `Cannot regioncross into banned parcel.` (4630) |
| `ban-expired-row` | 50 128 | 1 | 50 128 | 898's `Expires == 0 \|\| Expires > now`: a stamp of 1 is never live, so the ban does not bind |
| `ban-row-other-agent` | 50 128 | 1 | 50 128 | 897 matches the agent id, so a row naming a stranger does not ban this one |
| `owner-exempt` | 50 128 | 1 | 50 128 | 884-885 exempts the parcel's own owner whatever the list says |
| `access-list-neighbour-west-closer` | 110 128 | 1 | **99.5 128.5** | the middle band is private and the agent is not on it (956-960), and the nearer free band is the west: 60 m against 118 m |
| `access-list-refused` | 150 128 | 0 | 150 128 | nothing admits, so the call refuses with `Denied access to private region Land-access-list-refused: You are not on the access list for that region.` (4634-4635) — and with the access-list sentence and not the ban one, which 4628 would have chosen had the band banned instead |
| `access-list-admitted` | 150 128 | 1 | 150 128 | an `AccessList.Access` row admits the agent it names (952-953), so the band admits and nothing moves |
| `access-list-expired-row` | 110 128 | 1 | **99.5 128.5** | 983's `Expires > now` fails on a stamp of 1, so the agent is restricted after all and moves west as the first access-list case does |
| `taxfree-exempt` | 50 128 | 1 | 50 128 | a tax-free estate turns every judgement off at 875, 906 and 788, so the configuration `banned-no-neighbour` refuses admits here |
| `estate-manager-exempt` | 50 128 | 1 | 50 128 | on the estate's managers list, so 881 and 912 exempt the agent from a ban on every band |

The five door rows, and what each pins:

| row | flags | look | start → end | what it pins |
| --- | --- | --- | --- | --- |
| `door-refused` | `-` | `-` `-` `-` | 50 128 → 50 128 | 1941's return: the rule answers false at 1940 and the method returns before either write, at 1987 or 1991, so the avatar stands where it stood and no packet goes out |
| `door-moved` | **8208** | 0 0 0 | 50 128 → **100.5 128.5** | flags 8 opens the gate at 1955 and sets `Flying` at 1958, so `tpflags` 1962-1964 is `ViaLocation \| IsFlying` — 16 \| 8192 — and the rule's move reaches the avatar |
| `door-god-banned` | **8208** | 0 0 0 | 50 128 → 50 128 | a god over a banned parcel, admitted and unmoved, and the packet **still goes out** — which is what tells this row apart from `door-refused`, where the position is the same and nothing is sent |
| `door-no-fly-bit` | **16** | **0 1 0** | 50 128 → 100.5 128.5 | flags 2 opens the same gate, leaves `Flying` alone so `tpflags` is `ViaLocation` alone, and runs the look leg at 1966-1973 on `<0, 3, 4>`: Z zeroed, normalised, 1972's `> 0.001` test on Y passing, so the packet carries `<0, 1, 0>` and not the caller's vector |
| `door-outside-region` | **8208** | 0 0 0 | 50 128 → **255.9 255.9** | 300 300 is narrowed by the door's own clamp at 1914-1938 to `RegionSizeX - 0.1f` on both axes, the rule's narrowing at 4598 and 4602 does not bind on 255.9, and every band admits |

**The two clamps are different numbers on purpose and the fixture witnesses
both.** `clamp-high-x` answers **255.5** and `door-outside-region` answers
**255.9**: the rule writes `RegionSizeX - 0.5f` at 4599 and the door writes
`RegionSizeX - 0.1f` at 1922, a tenth of a metre at the door and half a metre at
the rule. `LocalTeleport` narrows before it calls, so by the time the rule tests
`< 0` and `>= RegionInfo.RegionSizeX` both are already false and the rule's
half-metre inset never binds from a script call; a port that reused one number
for both would be wrong in one direction or the other, and these two rows are
where it shows.

`banned-neighbour` and `door-moved` agree exactly at **100.5 128.5**: the rule's
move and the door's move are the same move, one recorded through the `ref`
parameters and the other through the presence's position after 1987 wrote it.
The rule row beside each door row carries the same configuration's answer, so a
reader who wants the rule's wording for a door configuration reads the rule row.

What the grid pins that Ferroan's own tests cannot:

- **The narrowing survives a refusal.** `clamp-then-refuse` is the row: an input
  of -50 under a configuration that refuses answers `allowed` 0 **and** `end_x`
  0, so a port that narrowed into a local, or that returned early before writing
  the `ref` parameters, fails on the pin's own figures and not on a transcription
  of them.
- **The rule's inset is 0.5 and the door's is 0.1.** Two rows, two numbers, and
  `clamp-band-kept` between them: 255.7 stands, because 4598 tests the region
  size and not the inset.
- **The god precedes the parcel.** `god-banned` and `god-no-parcel` are admitted
  over a configuration the non-god rows refuse, and `door-god-banned` shows the
  packet still going out at 1988 — so a port that ran the god fold after the
  null-land check, or that let a refusal suppress the send, reddens both.
- **The ranking is by distance from the centre and not by band order.**
  `banned-neighbour-ranks-by-distance` and `access-list-neighbour-west-closer`
  stand on opposite sides of the banning band and answer east and west
  respectively; 6239's strict `<` and 6233's exclusion of the parcel under the
  agent are what the two together pin.
- **The move succeeds.** Four rows — `banned-neighbour`,
  `banned-neighbour-ranks-by-distance`, `access-list-neighbour-west-closer` and
  `access-list-expired-row` — answer `allowed` 1 with an `end_*` that is not the
  input, because 4641-4642 write the marched point back and 4645-4646 admit. A
  port that refused on a ban instead of moving would answer 0 on all four.
- **The access-list sentence names the region and the ban sentence does not.**
  `access-list-refused` carries the whole sentence in hex, region name and all,
  so the interpolation at 4634-4635 is recorded and not reconstructed; the reason
  the rig names every scene `Land-<name>` is that `GridService.RegisterRegion`
  refuses a duplicate name (`GridService.cs` 319, reached through the throw at
  `Scene.cs` 2425) or an overlapping location (245).
- **The `IsFlying` bit is witnessed.** Three rows answer 8208 and one answers 16,
  so a port that never set `Flying`, or that built `tpflags` from the caller's
  flags instead of the presence's after 1957-1960, answers 16 on all four.
- **The look the packet carries is not the look the caller asked for.**
  `door-no-fly-bit` asks `<0, 3, 4>` and records `<0, 1, 0>`: 1970 zeroes Z,
  1971 normalises and 1972's test on Y passes. The three flags-8 rows record
  `<0, 0, 0>` instead, which is the presence's own `Lookat` — flags 8 has no bit
  2 or 4, so 1966-1985 leaves it alone.

The consuming tests are
`crates/ferroan-scene/src/frame/tests/land_restriction_replay.rs`, registered as
`mod land_restriction_replay` in `crates/ferroan-scene/src/frame.rs`. Four bodies
read it. `every_recorded_rule_matches_the_pin` holds
`Scene::test_land_restrictions`
(`crates/ferroan-scene/src/frame/scene_ban_enforcement.rs` 980) against every
`rule` row's `allowed`, its two `ref` parameters after the call and its reason,
the reason decoded from the hex of its own UTF-8 bytes.
`every_recorded_door_matches_the_pin` holds `Scene::scene_call` on the binding's
arm (`crates/ferroan-scene/src/frame/scene_local_teleport.rs` 268) against every
`door` row's answer, the pose before it and after it, and — where the row carries
a `tpflags` — the one `ServerTeleport::RequestLocalTeleport` the door asked the
circuit for, with its word, its look and its position.
`the_recording_and_the_oracles_case_table_agree` holds the recording to the
oracle's own case table by name, by order and by kind, and to the pin the fixture
names. `a_non_finite_velocity_is_refused_and_counted` is this row's one bound and
reaches it through the same arm.

The figures are compared **exactly** and not with a tolerance. Both sides are
`f32`: the oracle writes `ToString("R")`, the shortest string that reads back as
the same single, Rust's parser returns the same single, and every figure this rule
computes is one operation on the region's size (`256 - 0.5`, `256 - 0.1`) or a
cell count times four plus a half. The access-list reason is therefore taken byte
for byte, name included: the replay builds its scene under the fixture's own
`Land-access-list-refused`, so a port that spelled the sentence differently or
interpolated another field reddens `access-list-refused` rather than passing on an
allowance.
[docs/found/Q511c.md](../../docs/found/Q511c.md) records the four pin callers of
the rule and every divergence this row leaves.