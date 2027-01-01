# The runtime's sort order over a deterministic battery

`battery.txt` is what the installed .NET 10.0.15 runtime's
`List<T>.Sort(Comparison<T>)` leaves 305 deterministic inputs in, under the
comparator the `GroupMemberData` cap's roles are sorted with
(`CompareRolesByMembersDesc`, `BunchOfCaps.cs` 2085-2088 at Pin10
`7dbaf74dd6d4c520d31875b7e37a31fade29323a` in
[REFERENCES.md](../../docs/REFERENCES.md), the call at 2229).

The order is not cosmetic. `List<T>.Sort` reaches `ArraySortHelper<T>`'s
introsort, which is **not stable**: among roles of an equal member count the
order is decided by the median-of-three pivot and by the two-ended scan around
it, and not by the input order. A stable sort therefore answers a different
document from the pin's on a mixed tie, and the cap's reply is bytes a viewer
parses. The three-role case the reviewer measured is in the cap's own recording:
`titles-mixed-tie` of
`fixtures/group-members/observations.json` holds Zeta, Alpha and Middle at 2, 2
and 3 members, the pin emitted M, A, Z and a stable sort emits M, Z, A.

## Format

The file opens with fourteen `#` comment lines naming the runtime, the tool, the
comparator and the role's width, and every non-comment line is one recorded
input:

```
tag=<the battery's shape> n=<length> in=<the input> out=<the result>
```

A role is three characters — its two-digit index in the input and its one-digit
member count — so a side is read by slicing and a role that moved is recognised
by its index. The result is a permutation of the input, which is what makes the
comparison a statement about the order and not about a lost or a repeated role.
Every length stays below a hundred and every count below ten so both widths
hold.

The battery's shapes are in [tools/sort-oracle/README.md](../../tools/sort-oracle/README.md):
four spreads at every length from 0 to 40 across the runtime's threshold, six
lengths past it, and the three shapes a median-of-three picks badly on.

## Regenerate

```sh
dotnet run --project tools/sort-oracle -- fixtures/dotnet-sort/battery.txt
```

The tool refuses to run unless `RuntimeInformation.FrameworkDescription`
contains `10.0.15`, the runtime this recording was measured on. Its generator is
a fixed LCG, so a re-run reaches the same inputs and any difference between two
recordings is the sort's and not the generator's.

## What reads it

`the_recorded_orders_are_replayed` in
`crates/ferroan-scene/src/dotnet_sort.rs` replays every line through the port
under the same comparator and compares the order it leaves. That port is Q731's,
written for the LLRAW lookup table over `float.CompareTo` and witnessed there by
`fixtures/llraw`; this recording is the second shape the engine has in the tree
and the one the cap needs, and Q762's second caller is the revisit trigger
[D-Q731](../../docs/decisions/D-Q731-scene-carries-its-own-introsort.md) names.

No test compares a digest of this file. The line-by-line replay is the witness,
and a truncated file fails it on the count of lines replayed rather than passing
quietly.