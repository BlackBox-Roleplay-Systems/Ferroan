# D96

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D96 | SQLite parcel access lists on startup and save | Start on stores with repeated parcel/avatar pairs and retain the distinct access entries loaded by Q60a, including different flags for the same avatar. For P2.9a, replace the access rows for the whole parcel, following `MySQLSimulationData.cs` line 751 at Pin8. Verify that Pin8 can start on the resulting SQLite store, including when the input contained repeated pairs. Q74a wires the object backup and writes no access rows. The access-row replace and the Pin9 restart check are Q74b. | Pin8 SQLite aborts during its startup save on the unmodified Q60a seed (TB128). Reinserting repeated parcel/avatar pairs would reproduce the failure on a swap back to C#. Approved for Q60b. |
