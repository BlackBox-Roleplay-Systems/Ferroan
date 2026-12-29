# `region.save-pending-uploads`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.save-pending-uploads` | 128 waiting savers | `crates/ferroan-region/src/fetch_caps.rs` | hard | no | C# caps nothing: each offer adds one `ItemUpdater`, and `ExpiringCapBase.Start(30000)` removes it 30 seconds later whether or not the bytes arrived. Ferroan keeps the same 30 second expiry and bounds the waiting list as well, on the number `region.pending-uploads` and `region.agent-uploads` already carry, so a region cannot hold an unbounded list inside that window. An offer past 128 answers `uploader limit reached` and grants no path. |