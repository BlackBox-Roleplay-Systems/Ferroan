# TB152

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB152 | 25 Nov 2026, Q61 | `EstateManagementModule.cs` `GetRegionFlags` (134–191) and `LLClientView.cs` `SendLandProperties` (6812–6822, 6867) at `c401bceecd` | `ParcelProperties` reads `DenyAnonymous`, `DenyIdentified`, `DenyTransacted` and `DenyAgeUnverified` from `GetRegionFlags`. That method never sets them. `GetEstateFlags` (2360–2404) does, and the properties send does not call it. The comment at 6813–6820 says the estate module folds the identified and transacted bits into the flags this packet reads. The four region-deny fields in the event are therefore false. Source inspection. | Viewers enforce these four fields from the event. A region that filled them from `GetEstateFlags` would disagree with Pin8 on the same estate. | Send the bits `GetRegionFlags` sets (D108). | Not filed yet |
