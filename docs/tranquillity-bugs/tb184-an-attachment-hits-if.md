# TB184

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB184 | 26 Nov 2026, Q208 | `Scene.Inventory.cs` `DeRezObjects` (2915–2921) at `c401bceecd` | An attachment hits `if (!sp.IsGod \|\| action != DeRezAction.Return \|\| action != DeRezAction.Delete) continue`. The two action tests cannot both be false, so the condition is always true and every attachment is skipped, including a god delete or return. Source inspection. | No viewer path in this item deletes an attachment. Viewers do not send that delete. | Attachments are not deleted. | Not filed yet |
