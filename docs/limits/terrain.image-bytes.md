# `terrain.image-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `terrain.image-bytes` | 16,777,216 bytes | `crates/ferroan-scene/src/terrain_image.rs` | hard | no | No matching cap. The pin bounds nothing on this path: `TerrainModule.LoadFromStream` (440–478) hands the stream it was given to `GenericSystemDrawing.LoadStream` (102–110), which decodes it with `SKBitmap.Decode` at whatever length the caller read, and neither the file read nor the upload path caps it before P5.18g. Ferroan refuses a body past this bound before a pixel is allocated. The value is the 16 MiB `asset.remote-body` and `modules.image-fetched-bytes` give the other two bodies this repository reads from outside. |
