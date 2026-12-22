# TB253

| # | Found | C# file (revision) | What goes wrong | Who depends on it | Ferroan does | Upstream |
| --- | --- | --- | --- | --- | --- | --- |
| TB253 | 7 Dec 2026, Q405 | libopenmetaverse `a3596616c1`, `OpenMetaverse.StructuredData/LLSD/NotationLLSD.cs` `GetStringDelimitedBy` (782) | The loop reads `(char)reader.Read()`; at the end of the text `Read` returns -1, which casts to U+FFFF, so a notation string or URI without its closing delimiter loops forever and grows the string until memory runs out. Seen with the C# probe: 123 of 5,556 inputs ran past its 3 s limit, all notation whose string or URI never closes, such as `<llsd><map></map></llsd>` read as notation. | Nobody: no peer sends unterminated notation on purpose. | Returns `LlsdError::Eof`, what the fixed C# would do. | Not filed |
