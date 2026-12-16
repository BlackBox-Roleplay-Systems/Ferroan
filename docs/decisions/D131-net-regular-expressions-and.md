# D131

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D131 | .NET regular expressions and composite formatting | Port the needed part of .NET's `System.Text.RegularExpressions` into a Ferroan crate, so exact matches, group order, `$` substitutions, the 250 ms timeout and .NET's error text match the pin. The same decision ports the needed part of `string.Format` for `osFormatString` | The source is MIT, as Ferroan is (D162). [PORTING.md](../PORTING.md) requires the original copyright line and the MIT notice on each derived file. [NOTICE.md](../../NOTICE.md) records the new source origin when that code lands. This decision does not copy the C# source. Settled by the maintainer on 26 November 2026. Regex: P4.34, P4.34b, P4.34c, P4.34d, P4.34e, P4.34f. Composite format: P4.35, P4.35b, P4.35c. [PHASE4-FUNCTIONS-PURE.md](../plans/PHASE4-FUNCTIONS-PURE.md) section 5, question 10, and [PHASE4-FUNCTIONS-COMMS.md](../plans/PHASE4-FUNCTIONS-COMMS.md) section 8, question 10 |
