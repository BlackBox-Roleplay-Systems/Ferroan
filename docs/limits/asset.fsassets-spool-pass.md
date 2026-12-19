# `asset.fsassets-spool-pass`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `asset.fsassets-spool-pass` | 256 entries processed per pass | `crates/ferroan-services/src/asset/fsfiles.rs` | soft | no | Pin8 enumerates the whole spool. Ferroan continues immediately after a successful batch and backs off after errors. Unrelated filenames count. The observed value of 257 means more than one batch: the cursor has seen 256 entries plus one buffered entry. |
