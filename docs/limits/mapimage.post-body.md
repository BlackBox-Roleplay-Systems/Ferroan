# `mapimage.post-body`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `mapimage.post-body` | 25,000,000 bytes | `crates/ferroan-services/src/mapimage/http.rs` | hard | no | The pin's add handler reads the whole request body with `StreamReader.ReadToEnd()` (`MapAddServerConnector.cs` 111–113) and `ServerUtils.ParseQueryString` then holds every field; no cap on this path. Ferroan bounds the read under `axum::body::to_bytes`: the upload's base64 alone may run to `mapimage.data-bytes`, and the body carries the other fields around it. A body past the cap is the empty 413 the grid's body bound answers, and the readout reports the cap and one more byte because the streamed size is unknown past the cap. `a_body_past_the_post_cap_answers_413_with_the_readout` in `crates/ferroan-services/tests/mapimage_http.rs` drives it. |
