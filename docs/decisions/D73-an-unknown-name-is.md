# D73

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D73 | An unknown name is answered from the cached miss | At `c401bceecd`, an id no grid service knows gets no `UUIDNameReply` the first time and `Unknown` and the id from the cache afterwards, for 30 minutes (TB89). Ferroan copies both, so every region on a mixed grid answers a viewer alike. `fixtures/avatars/names.cap` records it and the `avatars` scenario checks it on C# and Ferroan. When the C# fix lands through a pin move, Ferroan follows it and the fixture is recorded again | Recorded by Q84 |
