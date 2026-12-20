# TB75

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB75 | 24 Nov 2026, Q58 | `Source/OpenSim.Region.Framework/Scenes/Serialization/SceneObjectSerializer.cs` `ProcessShpMedia` (1564–1586) (`c401bceecd`) | A media element that is not escaped XML leaves the rest of that part damaged. The material override is absent, the scale is zero, and the sit orientation is identity | Nobody. A viewer does not need those fields cleared | Ferroan keeps the fields that follow (D59). The probe records the damaged pin output | Not filed yet |
