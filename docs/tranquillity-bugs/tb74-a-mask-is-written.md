# TB74

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB74 | 24 Nov 2026, Q58 | `Source/OpenSim.Region.Framework/Scenes/Serialization/SceneObjectSerializer.cs` `ProcessBaseMask` (1085) and the mask writer (1728–1732) (`c401bceecd`) | A mask is written as unsigned text and read as a signed int. A mask with bit 31 set refuses the whole object. The other four masks use the same read | Nobody. A viewer does not need the object to be dropped | Ferroan reads the unsigned value (D58). The probe records the pin returning no group | Not filed yet |
