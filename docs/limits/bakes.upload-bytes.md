# `bakes.upload-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `bakes.upload-bytes` | 6,000,000 bytes | `crates/ferroan-region/src/viewer_bakes.rs` | hard | no | `SimpleBinaryHandler.MaxDataSize` on the baked-texture uploader. A larger second POST is 413 and leaves the uploader in place. The first POST is a short LLSD body. `region.cap-body-bytes` still reads the body before this check. |
