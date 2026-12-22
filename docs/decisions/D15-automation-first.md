# D15

| # | Decision | Chosen | Notes |
| --- | --- | --- | --- |
| D15 | Automation first | A check a program can make is made by a program. Region and service behavior is checked by `ferroan-bot` scenarios, and by Ferrobot sessions (D17), in the live harness against a local Tranquillity region, in CI. A person with Firestorm checks each phase gate, following `docs/MANUAL_CHECKS.md` | Volunteers are few and viewer sessions are slow to repeat. The bot sees what the server sends, not what Firestorm draws, so the phase-gate check stays |
