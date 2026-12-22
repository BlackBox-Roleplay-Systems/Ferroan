# `modules.image-fetched-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `modules.image-fetched-bytes` | 16 MiB per fetched image body | `crates/ferroan-modules/src/draw/image.rs` | hard | no | No matching cap. The pin reads a dynamic texture's `Image` response whole with `ReadAsByteArrayAsync().Result` (`VectorRenderModule.cs` 1019) and hands it to `SKImage.FromEncodedData` at 1020 at whatever length the URL answered. Ferroan reads it under a `Take`, so the buffer cannot grow past the bound plus the one byte that tells an exact fit from an overflow, and a body past it is refused before a pixel is allocated. The bound is the 16 MiB `asset.remote-body` gives, the other body this repository fetches from outside. |
