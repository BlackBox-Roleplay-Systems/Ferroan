# D29

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D29 | XAsset bugs that lose or hide a row | TB27 to TB30 and TB33 have no viewer or other server that needs the broken result. Ferroan stores on the MySQL transaction (TB27), reads `XAssetsMeta` for exists (TB28) so a chained migrate keeps the asset (TB33), returns the PostgreSQL metadata page with `LIMIT` count `OFFSET` start (TB29), and on PostgreSQL deletes only the meta row (TB30). The data row stays on both databases: rows are shared by hash, there is no reference count, and deleting an unused data row races a concurrent store that found the hash and skipped its insert. MySQL delete already removed only the meta row. `live assets --backend xasset` lists those ids until the pin moves. TB19 and TB20 on `AssetService` stay matched | The C# fixes are pending upstream. Recorded by Q22c |
