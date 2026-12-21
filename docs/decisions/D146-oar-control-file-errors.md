# D146

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D146 | OAR control-file errors that do not change the load | Ferroan refuses the archives Pin8 refuses and loads the ones Pin8 loads, for the third-review control files. Where both refuse, the error text and the line and position stay Ferroan's. A bare CR does not start a line. An entity in an attribute value is decoded. | Pin8's `XmlTextReader` reports different text for that other malformed input, counts a bare CR as a line end, and leaves an attribute entity for `int.Parse`. The fixture names those archives. Nothing depends on that text. The cases that change whether the archive loads match the fixture. Recorded by Q214. |
