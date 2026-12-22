# TB3

| # | Found | C# file | What went wrong | Fixed in | Pin that brought it in | Regenerated |
| --- | --- | --- | --- | --- | --- | --- |
| TB3 | 18 Nov 2026, live harness | `Source/OpenSim.Framework.Console/CommandConsole.cs` | A console question with no input to answer it threw `NullReferenceException` | `158fb979aa` (Tranquillity PR #416) | `8583218` (#24) | No fixture captured it; the harness supplies its answers |
