# TB79

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB79 | 24 Nov 2026, QR20 | `Source/OpenSim.Framework/ChildAgentDataUpdate.cs` `SetLookAt` (421–434) (`c401bceecd`) | A look whose X and Y are both zero stores unit Z as the at axis and keeps the up axis `CopyTo` already stored in `CameraUpAxis`. A non-zero horizontal look is normalised, with left perpendicular and up as unit Z | Nobody. A viewer does not need the at axis to be unit Z | Ferroan keeps unit X as the at axis, unit Y as left, and unit Z as up (D64). A horizontal length squared that is not above 1e-6 is that zero look. `live compare region` does not read look axes, so the report allow-list stays empty | Not filed yet |
