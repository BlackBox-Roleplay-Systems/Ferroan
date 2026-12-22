# TB128

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB128 | 25 Nov 2026, Q60b | `Scene.cs` 952 and `SQLiteSimulationData.cs` 1045–1070, 2919–2923 (Pin8 `c401bceecd`) | The live region failed to start on the unmodified Q60a parcel seed. Pin8 saves each loaded parcel. With repeated (parcel, avatar) access rows, the first delete removes every row for the pair. The next delete affects zero rows and the startup save raises a concurrency exception. | No known viewer or server dependency. | Ferroan starts and retains distinct access entries, including different flags for one avatar (D96). The P2.9a SQLite writer will replace access rows by parcel as MySQL does and must produce a store that Pin8 can reopen. | Not filed yet |
