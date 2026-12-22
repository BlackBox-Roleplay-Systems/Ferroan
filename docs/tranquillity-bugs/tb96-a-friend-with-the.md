# TB96

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB96 | 25 Nov 2026, Q62 | `PermissionsModule.cs` 1275, 1314, 1986 (`c401bceecd`) | A friend with the owner's grant to modify objects can edit and move a transferable prim, but cannot delete or take it. Both delete overloads and take check friendship with the object's UUID in place of the actor's | No dependency identified | Q64 reproduces all three denials. The Pin8 oracle also distinguishes a grant to the root (client delete and take) from one to the addressed child (UUID delete). P1.8 must cover the acting friend's grant when implementing friend permissions | Not filed yet |
