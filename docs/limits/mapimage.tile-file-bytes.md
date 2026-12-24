# `mapimage.tile-file-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `mapimage.tile-file-bytes` | 8,000,000 bytes | `crates/ferroan-services/src/mapimage/service.rs` (the served read) and `crates/ferroan-services/src/mapimage/zoom.rs` (the worker's read-back) | hard | no | The pin reads any size: `GetMapTile` copies the whole file into a `MemoryStream` (`MapImageService.cs` 188–193) and the zoom worker's `GetExistingTileImage` (522–557) reads each child back uncapped. Ferroan bounds a served or read-back tile file's size at 8,000,000 bytes; a file past the cap is refused through this readout and answers the water or missing-tile fallback, exactly as an unreadable file does at the pin. `a_served_file_past_the_size_cap_answers_the_water` in `crates/ferroan-services/tests/mapimage_http.rs` drives the served side. |
