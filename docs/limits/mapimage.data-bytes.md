# `mapimage.data-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `mapimage.data-bytes` | 6,000,000 decoded bytes | `crates/ferroan-services/src/mapimage/http.rs` | hard | no | The pin decodes the upload with `Convert.FromBase64String` (`MapAddServerConnector.cs` 124) at any length and holds the decoded array in memory; its only guards before the image decoder are the ten-byte floor (125–129) and the decode-failure catch. Ferroan bounds the base64 text before decoding — a text whose decoded-size estimate `len.div_ceil(4) * 3` runs past the cap is refused — and answers the pin's `Bad request.` failure XML, the same answer the pin's catch gives for a base64 the runtime refuses. The ten-byte floor is the pin's own and carries no id. `a_data_field_past_its_cap_is_refused_before_the_decode` in `crates/ferroan-services/tests/mapimage_http.rs` drives it and asserts no tile file is written. |
