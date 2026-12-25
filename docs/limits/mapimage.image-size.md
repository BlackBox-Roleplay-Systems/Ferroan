# `mapimage.image-size`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `mapimage.image-size` | 16,777,216 pixels (4096x4096) | `crates/ferroan-services/src/mapimage/service.rs` | hard | no | The pin has no pixel cap: `SkiaImageUtils.TryDecodeFromBytes` / `TryDecodeFromJ2K` (`MapImageService.cs` 105–106) decode whatever Skia accepts in full, and the 256x256 test (116) runs only after that decode, so a decompression bomb is allocated before it is refused. Ferroan probes the header first and refuses an upload whose dimensions run past the pixel count through this readout; the answer is the pin's exception path — `Unexpected server error` — because at the pin an unbounded decode of data it cannot finish is what throws into the connector's catch. `an_image_past_the_pixel_cap_answers_the_pin_s_exception_path` in `crates/ferroan-services/tests/mapimage_http.rs` drives it with a real 4097x4096 PNG. |
