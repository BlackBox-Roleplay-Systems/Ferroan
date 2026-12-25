# Local-teleport fixture

The local teleport's evidence: what the pin's `ScenePresence.LocalTeleport`
(1909-2000, its boundary clamp 1914-1938 and its momentum gate 1993-1997)
answers over a real TestScene presence, at Pin10.
[tools/local-teleport-oracle](../../tools/local-teleport-oracle/README.md)
records it and `cargo xtask local-teleport verify` holds it against the pin, so a
pin move fails until someone re-runs `generate` and confirms the figures still
match.

`local-teleport.txt` carries sixteen rows — 14 space-separated columns:

```
name
in_x in_y in_z  in_vx in_vy in_vz
out_x out_y out_z  out_vx out_vy out_vz  actor
```

The name says which case. `in_*` is the `newpos` and `newvel` the case hands
`LocalTeleport` at 1909 — the request's own figures, before the clamp narrows
them. `out_*` is `OffsetPosition` (`m_pos`, 856-858) and `Velocity` (`m_velocity`,
read through the actor-free getter 875-889) after the call. Floats are the
round-trippable `R` format, so a `NaN` or an infinity appears as the word the
pin's own formatting produces rather than as a number. The header names the
revision the rows ran at.

**`out_v*` is the subject of the fixture and `out_x`/`out_y`/`out_z` are not
compared.** The position columns are the pin's placement, and Ferroan's placement
is `place_teleport` (`crates/ferroan-scene/src/frame.rs`), a different rule the
tests beside it pin; this row's subject is the velocity. They are recorded and
parsed all the same, so a row whose landing is not three numbers fails the parse
rather than passing as a short row, and `cargo xtask local-teleport verify` holds
their figures against a fresh run at the pin.

The clamp is what the position columns show and the velocity columns prove. An
axis whose position the clamp puts at the region edge zeroes the velocity
component that points **outward** and keeps the one that points inward:

| row | position | velocity in | velocity out | what it pins |
| --- | --- | --- | --- | --- |
| `interior` | 128 128 40 | 3 -4 5 | 3 -4 5 | no axis clamped, the velocity passes through whole |
| `x-low-edge` | 0 128 40 | -2 3 0 | 0 3 0 | 1914-1919: position to 0.1, negative X zeroed, positive Y kept |
| `x-high-edge` | 256 128 40 | 2 -3 0 | 0 -3 0 | 1920-1925: position to 255.9, positive X zeroed |
| `y-low-edge` | 128 0 40 | 3 -2 0 | 3 0 0 | 1927-1932, the same pair on Y |
| `y-high-edge` | 128 256 40 | -3 2 0 | -3 0 0 | 1933-1938 |
| `corner-high` | 256 256 40 | 2 2 0 | 0 0 0 | both axes clamped, both outward components zeroed |
| `corner-low` | 0 0 40 | -2 -2 0 | 0 0 0 | the same from below |

The two that tell a clamp reading the request apart from one reading its own
output are `inward-kept-low-x` (0 128 40, velocity 2 0 0 → **2** 0 0) and
`inward-kept-high-x` (256 128 40, velocity -2 0 0 → **-2** 0 0): at an edge only
the outward component goes, so an inward one survives a clamped axis. A clamp
that zeroed both components at an edge, or that tested the clamped position
against the velocity's sign after writing it, answers zero on both rows.

Five rows carry a non-finite velocity, and the clamp answers each by a sign test
and not by a finiteness one. `nan-x-interior` and `nan-x-high-edge` keep a `NaN`
in place, because `NaN < 0` and `NaN > 0` are both false and so neither 1917 nor
1923 fires; the high-edge row is the case that tells a clamp comparing against a
`NaN` apart from one that dropped it. `inf-interior`, `inf-pos-high-edge` and
`inf-neg-low-edge` split on position: an infinity survives inside the region,
where neither test fires, and an edge zeroes one, because `inf > 0` and
`-inf < 0` are both true.
`large` and `max-finite` record that the pin sets no bound on the momentum at
all — `m_velocity` carries `1e6` and `float.MaxValue` (`3.4028235E+38`) out of
the call unchanged, and Ferroan's handler matches both. The three rows it does
**not** match are `nan-x-interior`, `nan-x-high-edge` and `inf-interior`, and
the divergence is
[docs/found/Q511b.md](../../docs/found/Q511b.md)'s fourth bullet: the pin stores
a non-finite velocity at 1996 and sends it at 1999, while Ferroan refuses one to
`[0, 0, 0]` for the pose and the stand-in, which integrates it, and lets the Jolt
character's own worker guard refuse it.

`actor` is `sp.PhysicsActor != null` after the call and is zero on every row. The
rig removes the presence's physics actor first
(`RemoveFromPhysicalScene`, 1821-1836), because `BasicPhysicsActor.SetMomentum`
(220-222) is an empty body and the `Velocity` getter reads through to a held
actor at 881 — so with an actor held the readback would answer the backend and
not the `m_velocity` the gate wrote at 1996. The boundary clamp reads no actor,
so what these rows record is the pin's clamp on the real path; only the actor's
own momentum is absent, and that is a no-op on BasicPhysics. The column is the
witness that nothing was shadowed, and
`the_recorded_rig_holds_no_physics_actor` holds it.

What the grid pins that Ferroan's own tests cannot:

- **The clamp's direction at each edge, in both directions.** Ferroan's tests
  compare `clamp_teleport_velocity` against a constant Ferroan wrote, which
  proves the four branches agree with each other and nothing else.
  `every_recorded_velocity_clamp_matches_the_pin` holds it against the recorded
  `out_v*` of all sixteen rows at exact bit equality, so a branch that zeroed the
  wrong component, or that read the clamped position, fails on the pin's own
  figures.
- **A `NaN` survives the clamp.** Not a Ferroan decision: 1917 and 1923 compare
  the component, and a comparison against a `NaN` is false in both directions. A
  host that filtered non-finite components before the clamp would answer `0` on
  both `nan-*` rows.
- **An infinity is zeroed only at an edge.** `inf-interior` keeps `Infinity` and
  `-Infinity`; `inf-pos-high-edge` and `inf-neg-low-edge` zero the one that
  points out. The pair says the clamp's two comparisons are sign tests and not
  finiteness tests.
- **No bound on the magnitude.** `max-finite` records `3.4028235E+38` coming back
  unchanged, so a host that clamped the momentum to a maximum speed would show up
  here. Ferroan does not bound it either: the arm's guard is a finiteness test, so
  the value reaches all three bodies as the pin's reaches its own, and
  `docs/found/Q511b.md` records what that leaves open at the stand-in's next step.

The consuming tests are in
[local_teleport_replay.rs](../../crates/ferroan-scene/src/frame/tests/local_teleport_replay.rs),
and five of them read these sixteen rows:
`every_recorded_velocity_clamp_matches_the_pin` re-runs the clamp over each row's
`in_*` and holds the answer against `out_v*`;
`the_recorded_rig_holds_no_physics_actor` holds the `actor` column and the reason
for it; `the_handler_writes_the_recorded_velocity_to_the_pose_and_the_stand_in`
drives every row through the frame's own `Request::Teleport` arm and holds the
pose's velocity and the stand-in's step velocity against the row's `out_v*`, with
a census of the thirteen rows that are written and the three whose recorded
velocity is not finite;
`the_handler_writes_the_recorded_velocity_to_the_characters_carry` holds the same
rows against a real Jolt worker's carry read-back, which is the leg the actor-free
rig cannot record; and `a_request_with_no_flag_still_writes_its_velocity` carries
the `flags` divergence the fixture cannot show, because every row here carries
`flags` 1.
