# TB80

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB80 | 24 Nov 2026, QR20 | `Source/OpenSim.Region.CoreModules/Framework/EntityTransfer/EntityTransferModule.cs` `ViewerEndPoint` (418–429) and `Source/OpenSim.Services.LLLoginService/LLLoginResponse.cs` `FillOutRegionData` (397) (`c401bceecd`) | When the viewer-address selector is enabled, the address given to the viewer is chosen for that viewer. Ferroan does not port the selector | A viewer that cannot use the address the region registered. The neighbour compare is loopback, so the registered address and the viewer address are the same | Ferroan gives the viewer the registered server address (D65). The region report allow-list stays empty | Not filed yet |
