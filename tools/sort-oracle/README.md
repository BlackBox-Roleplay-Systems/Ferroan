# Sort oracle

Records the installed .NET runtime's own sort order over a deterministic battery
of inputs, for the `GroupMemberData` cap's role sort (Q762, P5.24b) in
`fixtures/dotnet-sort/battery.txt`. It does not build Tranquillity, does not run
Ferroan and is not part of `cargo xtask check`.

Regenerate from the repository root:

```sh
dotnet run --project tools/sort-oracle -- fixtures/dotnet-sort/battery.txt
```

The program refuses to run unless `RuntimeInformation.FrameworkDescription`
contains `10.0.15`, the runtime the committed recording was measured on, the way
`tools/culture-oracle` and `tools/time-oracle` pin theirs: any other runtime
prints its own description and exits 1. The refusal is not ceremony here. The
order the battery records is the runtime's introsort's — `Array.IntrosortSizeThreshold`,
its median-of-three pivot, its two-ended scan and its `2 * (log2(n) + 1)` depth
limit are all the runtime's — and a runtime move can move any of them, so a
recording taken over an unmeasured runtime would be a claim about a sort nobody
ran.

## Why the oracle runs the runtime's sort itself

The cap's success path reaches `roles.Sort(CompareRolesByMembersDesc)`
(`BunchOfCaps.cs` 2229 at Pin10
`7dbaf74dd6d4c520d31875b7e37a31fade29323a` in
[REFERENCES.md](../../docs/REFERENCES.md), the comparator at 2085-2088 being
`-(x.Members.CompareTo(y.Members))`), and `List<T>.Sort(Comparison<T>)` reaches
`ArraySortHelper<T>.IntrospectiveSort`, which is `internal`. Nothing in the
public surface asks the runtime what order it leaves a mixed tie in, so the
question cannot be settled by calling it. `Program.cs` therefore calls
`List<Role>.Sort` over the cap's own comparator — the same call the cap's line
reaches — and records the answer.

The recording is not evidence about Tranquillity. The sort belongs to the runtime
and not to the grid, no pin source is read, and the tool is the shape
`tools/culture-oracle`, `tools/time-oracle` and `tools/webutil-oracle` took:
a runtime probe committed rather than left as a scratch file, because a scratch
probe's evidence is a loss the round that ran it takes with it.

## The battery

`Battery.Lines()` builds the inputs, and the generator is a fixed LCG
(`0x5eed0000`, `* 1664525 + 1013904223`, `>> 8 & 0xff`), so a re-run over a new
runtime reaches the same inputs and any difference is the sort's and not the
generator's. Every role is three characters — its two-digit index in the input
and its one-digit member count — so the Rust side reads a line by slicing and
recognises a role that moved by its index. Counts stay below ten and every
length below a hundred so both widths hold.

The shapes, 305 inputs in all:

- `rand1`, `rand2`, `rand4`, `rand8` — every length from 0 to 40 across the
  threshold, in four spreads. `rand1` is the all-equal run, which is what the
  small-case networks leave alone and the partition does not.
- `big2`, `big4`, `big8` — lengths 48, 63, 64, 65, 96 and 99, past the threshold
  where `PickPivotAndPartition` runs and the depth limit can be reached.
- `zig`, `asc`, `desc` — lengths 0 to 40 in the three shapes a median-of-three
  picks badly on: an alternating 0/3 run, an ascending `i % 8` run and a
  descending `7 - (i % 8)` run.

## What reads it

`the_recorded_orders_are_replayed` in
`crates/ferroan-scene/src/dotnet_sort.rs` replays every non-comment line through
the port under the cap's comparator and compares the order it leaves with the
recorded one. The engine is Q731's, written for the LLRAW lookup table over
`float.CompareTo`; Q762 made it the cap's second caller, which is the revisit
trigger [D-Q731](../../docs/decisions/D-Q731-scene-carries-its-own-introsort.md)
names and which
[D-Q762](../../docs/decisions/D-Q762-region-shares-the-scenes-introsort.md)
records.

The cap's own witness is narrower and closer to the bytes: the row
`titles-mixed-tie` of
`fixtures/group-members/observations.json` holds three roles at 2, 2 and 3
members and the pin answered M, A, Z, which
`every_recorded_cap_row_answers_the_pinned_bytes` compares byte for byte. A
stable sort answers M, Z, A and fails that row.