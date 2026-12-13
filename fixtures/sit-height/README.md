# Sit-height fixture

The engine-seat height chain from the pin's own `AvatarAppearance`, recorded
by [tools/sit-height-oracle](../../tools/sit-height-oracle/README.md) and
checked by `cargo xtask sit-height verify`.

`heights.txt` carries one row per grid height — `avatar_height box_z
seat_z` — where `box_z` is the pin's `AvatarBoxSize.Z` after its
`SetSize` ran (the clamp to 0.1..32, the `AVBOXAJUST` 0.2 addition and the
`AVBOXMINZ` 1.2 floor, `AvatarAppearance.cs` 488-514) and `seat_z` is
`box_z * 0.5`, the `m_sitAvatarHeight` the pin's `SendSitResponse` reads
(`ScenePresence.cs` 3500-3501) over the engine fallback (3516). The header
names the revision the figures ran at; a pin move fails `verify` until
someone re-runs `generate` and confirms the chain still holds.

The grid covers every branch the Z path has: below the clamp (0.05, 0.1),
the box floor (0.5, 0.99), the floor boundary (1.0), the linear span
including the seated-cross capture's default 1.9 (1.7, 1.9, 2.5), and the 32
clamp with a height past it (32.0, 40.0). The clamp's 0.1 lower bound is not
separately observable for Z — the box floor masks it for every height below
1.0 — and the fixture does not pretend otherwise.

The consuming test is `the_engine_seat_height_matches_a_pinned_run` in
`crates/ferroan-scene/src/sit.rs`: it asserts `sit_seat_height` against the
recorded seat figures, so a wrong clamp, adjust or floor in the port turns
it red where the transcribed unit tests and the one-height capture cannot.