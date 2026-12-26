# `live.hg-reply-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `live.hg-reply-bytes` | 1 MiB | `xtask/src/hg_pair.rs` | hard | no | No C# counterpart. The hypergrid pair's recording (`cargo xtask live hg-pair`) probes each grid's Robust over a raw socket and reads one reply through a capped reader: the read accumulates in 8 KiB chunks and refuses as soon as the total would pass the bound, naming the id and reporting through `ferroan_diag`, so a grid that answers unboundedly is never allocated whole. The largest reply the recording carries is the known-name `link_region` struct at 807 bytes at Pin10; the bound is the same 1 MiB the fixture readers use (`grid_capture.rs`'s `MAX_BODY`). |