# `live.hg-log-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `live.hg-log-bytes` | 32 MiB | `xtask/src/grid_hg.rs` | hard | no | No C# counterpart. The second grid's verification reads its HG Robust log through a capped reader: the read takes at most 32 MiB plus one byte and refuses past the bound, naming the id, so a runaway log is never allocated whole and the refusal leaves this readout. The bound is the same 32 MiB `live.rs`'s `read_capped` and `log_contains` apply to the harness's older log reads; those predate this bound's id. The avatar service's log read reports its own 64 MiB bound the same way (`live.log-bytes`), which is the pattern this follows. |