# `live.hg-dump-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `live.hg-dump-bytes` | 4 MiB | `xtask/src/hg_pair.rs` | hard | no | No C# counterpart. The hypergrid pair's recording (`cargo xtask live hg-pair`) reads each grid's `regions` table through the schema server's `mysql` client and caps what it accepts: a dump larger than 4 MiB is refused, naming the id and reporting through `ferroan_diag`, so a store full of rows is never allocated whole. The pair's grids hold one region row each at Pin10; the bound leaves room for the column list the dump mirrors from `grid_compare.rs` without admitting an unbounded table. |