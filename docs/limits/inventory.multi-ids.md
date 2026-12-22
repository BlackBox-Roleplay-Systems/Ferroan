# `inventory.multi-ids`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `inventory.multi-ids` | 4,096 ids | `crates/ferroan-services/src/inventory/http.rs` | hard | no | No matching cap. `HandleGetMultipleFoldersContent` allocates `new UUID[COUNT]` and runs one `GetFolderContent` per slot, and `HandleGetMultipleItems` runs one read per id of the `ITEMS` list (`XInventoryInConnector.cs` 356, 622); neither bounds the count. Ferroan refuses a `COUNT` or an `ITEMS` list past 4,096 before it allocates or fetches, which answers the Failure document. The readout's observed value is the count or the list length the request carried. |
