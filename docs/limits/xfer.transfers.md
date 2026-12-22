# `xfer.transfers`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `xfer.transfers` | 256 concurrent transfers per region | `crates/ferroan-scene/src/xfer.rs` | hard | no | `RequestXfer` (`XferModule.cs` 258) starts one transfer per xfer id the `Transfers` table (43) does not already hold, and `RemoveOrDecrementFile` (281) makes each registered file single-use, so the live count is bounded by what producers registered; the pin caps neither the count nor the bytes. Each transfer holds an `Arc` of the registered buffer and not a copy, so the bound is a table-size backstop at the registered-files bound, and a refusal comes before the file is spent, leaving it for a later request. |