# D30

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D30 | FSAssets plugin bugs that lose a row or refuse a second store | TB22, TB35 and TB39 have no viewer or other server that needs the broken result. Ferroan drops code points above U+FFFF from a MySQL name and description before insert, and a failed insert is an error (TB22). A second store of an existing PostgreSQL id answers that id and updates `access_time` only (TB35). A PostgreSQL delete of a non-uuid deletes nothing and returns false (TB39). `cargo xtask asset fsassets-cross` lists TB22 on MySQL and TB35 and TB39 on PostgreSQL. Files, HTTP and the live run are later items. TB19 and TB20 on `AssetService` stay matched | The C# fixes are pending upstream. Recorded by Q23a |
