# `llsd.xml-attrs`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `llsd.xml-attrs` | 256 | `crates/ferroan-llsd/src/xml_llsd.rs` | hard | no | `XmlTextReader` has no cap on the attributes one start tag carries, and `DeserializeLLSDXml` parses a 20,000-attribute document in 8.7 ms (probe: attrs-20000-distinct, .NET 10.0.15). This reader's duplicate-attribute check walks the stored attributes of the tag per attribute, so the scan grew as the square of the count while the input stayed inside the caps its callers hold: 1,000 attributes 5 ms, 20,000 1.5 s and 80,000 28.5 s on the debug build, and a 4.3 MB document — inside the 8 MiB `region.cap-body-bytes` cap — did not finish inside 90 s. A start tag holding more than this is refused. The encoder writes no attributes on LLSD value elements; OpenMetaverse reads `encoding="base64"` and xmlns declarations only. |
