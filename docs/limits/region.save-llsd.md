# `region.save-llsd`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.save-llsd` | 2 MiB on one saved-asset capability reply | `crates/ferroan-region/src/fetch_caps.rs` | hard | no | C# bounds no reply: `LLSDHelpers.SerialiseLLSDReply` writes the reply's own fields, and none of `LLSDAssetUploadResponse`, `LLSDAssetUploadError` or `LLSDAssetUploadComplete` carries a caller's text except the item id and the asset id, both fixed-width. The bound is Ferroan's, on the number `inventory.fetch-llsd`, `region.object-media-llsd` and `region.experience-llsd` already carry, and guards the reply against a future field that does carry text. A reply past it is refused with an empty 400. |