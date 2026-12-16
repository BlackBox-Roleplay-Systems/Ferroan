# TB102

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB102 | 25 Nov 2026, Q59 | `CoalescedSceneObjectsSerializer.cs` `TryFromXmlData` (183–248 at `c401bceecd`) | A bundle that reads from a string fails from the same UTF-8 bytes, with or without a final NUL. The byte reader closes its stream before seeking back to load the document | No observable effect at Pin8. No caller uses this overload. `ModifySerializedObject` (386–387) decodes with `Utils.BytesToString`, sanitizes and calls `TryFromXml(string)`. `GetObjectsToRez` (3147) decodes and sanitizes before reading placement | Follow the asset callers. The oracle also records both unused-overload refusals (D83) | Not filed yet |
