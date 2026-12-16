# D83

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D83 | Reading coalesced inventory assets | Follow Pin8 asset callers: drop one final NUL, replace invalid UTF-8 and sanitize XML. Retain the object reader's empty shape for a part missing its shape. | Approved for Q59. `ModifySerializedObject` (386–387) passes `Utils.BytesToString` and `SanitizeXml` output to `TryFromXml(string)`. `GetObjectsToRez` (3147) uses the same decoding before reading placement. The unused `TryFromXmlData` failure (TB102) is unobservable. Writing a missing shape throws in Pin8 (TB103). |
