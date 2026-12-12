# Offline IM HTTP fixtures

Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a` replies for `POST /offlineim`, and the `im_offline` rows behind them.

| File | Backend |
| --- | --- |
| [service.json](service.json) | SQLite, a copy of [IM_Store.db](../db/sqlite/IM_Store.db) |
| [row-cells.json](row-cells.json) | SQLite and MySQL identifier cells — the two pinned row readers' matrices, captured live |

`cargo xtask offlineim service-generate` rewrites it and `cargo xtask offlineim service-verify` checks it. The oracle is [tools/offlineim-oracle](../../tools/offlineim-oracle/README.md).

## What the file holds

88 steps over 30 principals: 72 `POST /offlineim` forms, 11 raw `REPLACE INTO` seeds, 3 counts, one `DeleteOld` and one default-cap block. 54 steps carry a row snapshot, each scoped to the one principal that step is about and each deduplicated against the previous snapshot in that scope, so a step records what changed rather than the whole table. The run uses a cap of 3, so the cap path is reached with few rows; `default_cap` records the pin's 25 separately, and the last block posts 26 forms for one recipient and compares every reply, the stored rows, the count and the reason.

The steps cover:

- the refusal forms — no `METHOD`, an unknown one, a lower-case one, an empty body, a shard header, a `METHOD=GET` with no `PrincipalID`, a braced id and an upper-case id;
- the five dialogs a region sends (`MessageFromAgent` 0, `MessageFromObject` 19, `GroupInvitation` 3, `InventoryOffered` 4, `GroupNotice` 32), a bucket, an odd-length bucket, a position past the `f32` range and a NaN position;
- the text the writer normalises — markup and entities, a wrapping line, a carriage return, and a control character the serializer refuses, which stores nothing;
- every field the form parser rejects — a bad dialog, a negative one, a bad `FromGroup`, `Offline`, estate, a fractional timestamp, a short position, a bad from, to, session or region id, a list field, and a `Dialog` and an `EstateID` each padded with U+00A0, which the pinned `byte.Parse` and `UInt32.Parse` refuse while a Rust `str::trim` takes every Unicode white space; a space-padded `Dialog` is the control, and it stores;
- the pin's two identifier readers and where they disagree — a `STORE` recipient in the hyphenated, the 32-hex, the `{...}` and the `(...)` forms and white-space-padded around one (all accepted and stored) and in `urn:uuid:` form (refused, nothing stored), and stored documents whose `fromAgentID` is braced or parenthesised (the `GET` answers normalise them to the hyphenated form) or a urn (the whole `GET` answers the failure document) — while the `GET` path's own `PrincipalID` refuses the `{...}` form the `STORE` path accepts, and answers white-space padding around the hyphenated form with the row it stores. The `GET` path's reader is the constructor and not `TryParse`, so it also ignores a tail past the 36 or the 32 characters it reads: `get principal with a trailing tail` and `get plain principal with a trailing tail` send a four-character tail on each grammar and both answer the success shape, the plain one with its row and the hyphenated one over an empty set because `GetMessages` deletes the rows it returns and `get padded principal` above had already read this principal's. `TryParse` carries the tail test in both branches and is what the SQLite cell reader runs, so the two readers of one principal disagree and the fixture records each;
- four seeded documents the reader must accept or refuse — reordered, an unknown element, a doubled element, a sparse one — and an unreadable one whose rows stay;
- the two-week expiry, seeded with an old, a recent and an undated row, and the delete that empties a recipient without touching the sender's other rows;
- `/offlineim/` and `/offlineim/extra`, the two paths `BaseHttpServer`'s trailing-slash trim and prefix match reach.

## What row-cells.json holds

The two readers the pin runs on `char(36)` identifier cells, captured live on 11 December 2026 by seeding each spelling into a fresh `im_offline` and asking the pinned plugin for the rows through the oracle's `get` op, and replayed by `crates/ferroan-services/src/offlineim/tests.rs` — offline against the capture at every run, and on the live backends by the cross-read's row-cell leg. The SQLite group is 22 spellings of one uuid under the pin's SQLite row reader, which seeds `UUID.Zero` and runs `UUID.TryParse` (`SQLiteGenericTableHandler.cs` 194–199): U+0020 padding on either side, the plain, upper-case and simple-32 forms read, and the braced, parenthesised, urn, garbage, control-padded, NUL-padded and empty spellings read as the zero uuid with the row still served. The MySQL group is what `char(36)` can hold and what the connector then accepts: `DBGuid.FromDB` under the connector's Guid mode (`MySQLGenericTableHandler.cs` 240–242) reads the plain, upper-case and zero spellings and throws `FormatException` on the simple-32, which arrives space-padded, on the garbage, the truncated and the empty — failing the whole get, which is the failure the port's row error answers. Six over-long spellings — braced, parenthesised, urn, NUL-trail, space-pad and tab-pad — the column refuses at `Data too long` before any reader sees them, and the capture records them where the seeding fails.

## What it does not record

`/offlineimfoo`, `/noface` and `/` are not steps. On the pin `BaseHttpServer` prefix-matches the handler key, so `/offlineimfoo` reaches the handler. Ferroan mounts `/offlineim`, `/offlineim/` and `/offlineim/{*rest}` and answers 404 to anything else, as `POST /auth` and `GET /texture` do. No caller uses a path the connector did not register.

The MySQL and PostgreSQL runs are not committed. The HTTP forms and the stored XML are the same C# service and the same serializer on all three backends; what differs is the store — row order, and the replace-against-append divergence of TB335. `crates/ferroan-services/src/offlineim/tests.rs` cross-reads the three pinned plugins against the three Rust stores on live MySQL 8.4 and PostgreSQL 16 instead, alternating writes between the two implementations and comparing the rows each side reads after every write. It also calls the oracle's `deleteold` mode per backend, so the two-week expiry runs on live MySQL and PostgreSQL rows and not on SQLite alone: an aged row and a recent row are seeded, the pinned connector deletes, the aged row is gone and the recent row stays on both implementations, and the port's own `delete_old` answers the same pair. `cargo xtask offlineim cross` runs it.

## Size

210,554 bytes, which is larger than the sibling service fixtures at 4 to 25 KB. Most of it is the 51 row snapshots: each stored message is the whole `GridInstantMessage` document the pin writes, and each of the 51 is a deliberate case — a different dialog, a different escaping, a different refusal, a different identifier form. Scoping every snapshot to one principal and deduplicating it against the previous one in that scope took the file from 1,014,238 bytes to this. The remaining reduction is to drop cases, and each one is a rule `crates/ferroan-services/src/offlineim/message.rs` implements.