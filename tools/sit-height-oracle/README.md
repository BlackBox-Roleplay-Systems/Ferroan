# Sit-height oracle

A `cargo`-free companion to Q198a (P3.78a) that records the engine-seat
height chain from the pin's own C#, so `sit_seat_height` has a consumer
checked against figures the port never computed. Every transcribed height
expectation in `ferroan-scene` — the 1.05, 1.1, 0.6 and 16.1 figures —
derives from the same `SetSize` clamp/`AVBOXAJUST`/`AVBOXMINZ` chain the code
under test re-implements, so a misread of `AvatarAppearance.SetSize` passed
all of them, and the one-height capture (`fixtures/seated-cross/rider-home.cap`,
the default 1.9 avatar) cannot exercise the box-height path distinctly.

What it records, and where each piece comes from:

- **The grid.** Ten avatar heights — 0.05, 0.1, 0.5, 0.99, 1, 1.7, 1.9, 2.5,
  32 and 40 — covering every branch of the Z path: below the clamp, the box
  floor, the floor boundary, the linear span including the capture's default,
  and the 32 clamp with a height past it. The fixture's coverage, and the
  clamp's 0.1 lower bound the box floor masks, are described in
  [fixtures/sit-height/README.md](../../fixtures/sit-height/README.md).
- **The box.** The pin's own `AvatarAppearance.SetSize`
  (`AvatarAppearance.cs` 488-514): the height clamped to 0.1..32, `AVBOXAJUST`
  0.2 added (44, 506), the box floored at `AVBOXMINZ` 1.2 (48, 511-512). The
  oracle runs it on a real `AvatarAppearance` and records
  `AvatarBoxSize.Z` after it ran.
- **The seat.** `m_sitAvatarHeight = PhysicsActor.Size.Z * 0.5`
  (`ScenePresence.cs` 3500-3501): the actor carries the box verbatim
  (`BasicPhysicsActor.cs` 34-39; `AddToPhysicalScene` passes
  `Appearance.AvatarBoxSize`, 5552), and the fallback adds the seat height to
  the sit point (3516). The recorded `seat_z` is exactly `box_z * 0.5`, and
  the consuming test re-checks that identity on every row.
- **Exact equality.** The fixture carries the pin's f32 results in
  round-trippable form, and `sit_seat_height` runs the same exactly rounded
  f32 steps in the same order — clamp, add, max, halve — so the test asserts
  equality, not a tolerance. The 1.7 row's `1.9000001`/`0.95000005` pair is
  the f32 sum, one ulp above the f32 nearest decimal 1.9 — a difference a
  transcribed 1e-6 tolerance rounds away. The battery shows the comparison
  biting: adjust 0.25, floor 1.0, clamp 16 and floor-before-adjust order
  each turn a row red; and an f64 detour through the box sum is the mutant
  the test correctly refuses, because the sum of two f32s is exact in f64
  and the rounding back is harmless.

OpenSim-NGC/OpenSim-Tranquillity @ `7dbaf74dd6d4c520d31875b7e37a31fade29323a`.

## Running

```
cargo xtask sit-height generate   # records fixtures/sit-height/heights.txt
cargo xtask sit-height verify     # the CI oracle gate; re-derives and compares
```

The gate resolves the pin checkout, builds the pin's `OpenSim.Framework`
from the task-owned scratch clone — no file is copied into this repository,
`Program.cs` is new Ferroan code — and compares the recorded figures with a
fresh run, ordinal string for string. A pin move fails `verify` until someone
re-runs `generate` and confirms the chain still holds; the fixture header
names the revision the figures ran at.

One environment note: the pin's projects carry Nerdbank.GitVersioning, which
computes the version height from the clone's commit history and refuses
shallow clones. A REFERENCES.md reference checkout may be clean and still
depth-1, and the mechanism's scratch clone inherits that shallowness — the
build then fails with "Shallow clone lacks the objects required to calculate
version height". The remedy is CI's own (`live-setup`'s `clone_at`): replace
`.scratch/oracle-sources/OpenSim-Tranquillity` with a blobless clone of the
pin's GitHub repository (`git clone --filter=blob:none`), detach at the
revision, and fetch the history's `version.json` blobs — NBGV's git reader
does not fetch a missing blob on demand, the CLI does. The mechanism then
reuses the deepened clone: the pin commit is present, so its fetch is a
no-op, and its scrub only touches the worktree.