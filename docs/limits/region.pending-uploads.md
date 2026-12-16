# `region.pending-uploads`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.pending-uploads` | 128 waiting uploads | `crates/ferroan-region/src/fetch_caps.rs` | hard | no | Each offered path stays until that upload completes or its 120 second timer fires, including one whose bytes are still being stored. Dropping the POST clears that slot. A new offer does not remove an earlier path that is still inside its timer. An offer while that agent's bytes are still being stored answers `Uploader busy processing previous request`. Another agent can still be offered a path. An offer when 128 uploads are already waiting answers `uploader limit reached`. [D45](../DECISIONS.md) is withdrawn. |
