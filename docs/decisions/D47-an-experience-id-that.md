# D47

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D47 | An experience id that is not a uuid is the zero id on MySQL | At `c401bceecd`, that cell stops the region's object load (TB63). When the text can be read, an unparsable id is the zero id. Ferroan reads the text and uses the zero id. The successful dump stores the zero id, so the load returns the region. There is no live compare for task inventory yet | Recorded by Q55a |
