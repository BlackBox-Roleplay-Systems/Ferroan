# `region.object-media-url-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.object-media-url-bytes` | 16 KiB per URL string | `crates/ferroan-region/src/object_media.rs` | hard | no | C# caps nothing here. Covers the navigate's `current_url` and an update face's `current_url` and `home_url`. A real URL runs to a couple of kilobytes; the bound stops one field of one face from spending the whole update cap on its own. Charged before the copy, on both doors, under each door's route; a refusal answers the pin's bad request. |
