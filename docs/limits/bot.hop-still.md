# `bot.hop-still`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `bot.hop-still` | 5000 ms | `tools/bot/src/scenario.rs` | hard | no | No matching wait. The bot identifies the owner by the destination full update during or after arrival. Logout requires a height within 0.05 m of the expected resting centre and 400 ms within 0.0005 m of the quiet interval’s starting height. Silence only counts after an in-band owner sample. The wait expires 5000 ms after the arrival grace. Pin9 stores `AbsolutePosition` from `ActivityDetector.DoOnMakeRootAgent` on a cross (lines 72–91) and again from `OnConnectionClose` (lines 100–119) at `41f18f983b`. `ScenePresence.Update` does not send a slow move of `POSITION_SMALLTOLERANCE` 0.05 m or less (lines 4060 and 4122–4126). Reaching the deadline refuses logout. |
