# D37

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D37 | Grid-user login and logout times use one date spelling | Ferroan writes `01/01/1970 00:00:00`, the same form as the account console. `DateTime.ToString()` follows the process culture; on an en-US machine the epoch is `1/1/1970 12:00:00 AM`, with a narrow no-break space before AM/PM on this runtime. A region parses either spelling with `DateTime.TryParse`. The service fixture folds both. Q26f compares the instant | Recorded by Q26b |
