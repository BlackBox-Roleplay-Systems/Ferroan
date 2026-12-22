# `region.object-media-whitelist-bytes`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.object-media-whitelist-bytes` | 64 KiB per face whitelist | `crates/ferroan-region/src/object_media.rs` | hard | no | C# caps nothing here. A real media whitelist is a handful of domains; the bound stops one stored face from carrying one huge array that every later get's reply floor counts back (`region.object-media-llsd` charges the whitelist text as it writes the face map). Charged per face whitelist, total, before the request's text is copied; a refusal reports this id and leaves the stored list untouched. |
