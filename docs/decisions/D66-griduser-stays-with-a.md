# D66

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D66 | GridUser stays with a teleport replacement | At `c401bceecd`, killing a stale root calls `GridUserService.LoggedOut`, which stores `Online` false for that user (TB81). The replacement is the same user and is left offline. A viewer does not need the replacement offline. Ferroan logs the old Presence session out and does not call GridUser logged out for a generation that is no longer current. There is no live compare of GridUser after a replaced root, so the report allow-list stays empty | Recorded by QR20 |
