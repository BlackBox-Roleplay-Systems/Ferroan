# IAR save fixtures

`save.json` is one Pin10 `save iar` observation in two parts, recorded by [the save oracle](../../tools/iar-save-oracle/README.md) at `7dbaf74dd6d4c520d31875b7e37a31fade29323a`. `digest.txt` is the SHA-256 of the recorded text, and `cargo xtask iar-save verify` requires both.

`cases` holds nineteen console lines. Each was run through `InventoryArchiverModule.HandleSaveInvConsoleCommand` against one in-process scene, in a working directory of its own so the command resolves its archive name there, and each records the log lines with their levels, the `OnInventoryArchiveSaved` event's succeeded flag and both counts and its exception, what the handler threw, the file the command left behind, that file's gzip SHA-256, the tar stream's SHA-256 inside it, and every member the pinned `TarArchiveReader` reads back — path, entry type, declared size, body and SHA-256 — in order.

The twelve sources `save.json` lists — eleven C# files and `Library/NDesk.Options.dll` — are byte-identical at Pin9 `41f18f983bb2bfc82e033fed410d361ba57d5aa4`, which is the revision the row's "the same member names Pin9 writes" and "Pin9 loads the archive Ferroan wrote" clauses name; `docs/found/Q684.md` carries the blob ids for those twelve and for `InventoryArchiveReadRequest.cs`, the load half's reader. A Pin10 recording therefore answers a Pin9 clause.

What the nineteen cover:

| case | what it pins |
| --- | --- |
| `default-tree` | the whole root of a three-folder tree at the default file name `user-inventory.iar`, control-file version 0.3, and the walk's order: each child folder's directory member and its whole subtree, then the folder's own items |
| `home-version` | `--home` writes control-file version 1.2 and the item XML's `CreatorData` and `CreatorID` tail |
| `noassets` | `--noassets` writes `assets_included` `False`, and the control file is one byte longer for it |
| `single-item` | a path that resolves to an item writes one member and no folder at all, and the `Found item` line names the path |
| `star-contents` | a trailing `*` saves the folder's contents and not the folder, so no `Loot/` directory member appears |
| `root-slash` | `/` saves the root's contents and not the root folder, the intuitive reading the comment at `InventoryArchiveWriteRequest.cs` 393–395 gives |
| `escaped-names` | a folder named `A/B & C` and an item named `Sword & Shield`: the member names carry `&#47;` and `&amp;`, the item body escapes `&`, and the gatherer's line quotes the escaped path |
| `same-name-folders` | two folders named `Loot` under one parent and a third nested in the second, which is what the id suffix on the member name is for |
| `deep-tree` | four levels, so the walk's path per level is recorded past one |
| `empty-inventory` | a root with no children writes the control file and nothing else, and the gatherer's summary reads `0 possible assets` with no second line |
| `missing-path` | a path that resolves to nothing fires the saved event with both counts at zero, logs the completion line and then the handler's own catch line, and leaves a zero-length file: the request's `FileMode.Create` ran and its gzip stream never saw a byte |
| `verbose` | `-v`'s four lines — `Saving folder` per folder and `Saving item` per item — and the order they fall in against the gatherer's |
| `unknown-user` | the lookup finds nobody, so two lines and no file |
| `bad-password` | the password is wrong, so two lines and no file |
| `usage` | fewer than six positions log the usage line and nothing runs |
| `unknown-creator` | an item whose creator resolves to no account: `MakeOspa` answers null, `WriteString(null)` leaves `<CreatorUUID />`, `CreatorData` is skipped and `CreatorID` is still written |
| `no-root-folder` | the user has no parentless folder, so the path resolution dereferences a null `rootFolder` and a `NullReferenceException` leaves the handler: no event, no member, an empty file |
| `home-null` | a bare `--home-` hands the value-storing delegate null and leaves the key in the dictionary, which is not the same answer as never giving the option: the handler's warning logs, the control file is version 1.2, and `Serialize` 289 concatenates the null URL as the empty string, so `CreatorData` reads `/<creator uuid>;Percy Shelley` and `CreatorID` is written |
| `special-chars` | an item named `Odd <tag>"q"'s` whose description carries `<`, `>`, both quotes, a CR/LF pair and two non-ASCII characters (`café — em dash`): the member body captures what the pin's `XmlTextWriter` writes for each family instead of the port's comment asserting it, and the member name carries the raw forms `EscapeArchivePath` leaves alone |

No case writes a `userprofiles/` member. `SaveUsers()` stays commented out at `InventoryArchiveWriteRequest.cs` 463–464, so the dictionary its only reader would drain is never filled, and the replay asserts the absence on every case rather than only on the ones whose options could have gathered creators.

Three log lines are recorded and are not the port's to reproduce: `SaveInvItem` 233–253's per-item `[INVENTORY ARCHIVER Warning]: item … references to  missing or damaged assets` and `Execute` 468–477's two `Debug` summaries. P5.68a (Q685) owns the gatherer, as the row's "Filters and assets are P5.68a" says, and reproducing them needs the `AssetType` names, the gatherer's 167-entry `ToSkip` table (`UuidGatherer.cs` 53–222) and an asset service to fail against. The scene's test asset service holds none of the seeded items' assets, so every gathered uuid fails and is ignored and the archives carry no `assets/` member either way — the same boundary [the load oracle](../iar/README.md) records. `crates/ferroan-scene/src/iar/save_replay.rs` names the three as templates, requires the count each case's members imply, and compares every other line exactly in level and text and in order.

The round trip each case records is the pin loading the archive the pin itself wrote, into a second user's tree, dumped in the canonical order the load oracle uses. It is the comparison target for `cargo xtask iar-save crosscheck`, which loads an archive *Ferroan* wrote through the same handler and requires the same tree. The ids the load mints are random, so the record folds them: a seeded id stays literal and a minted one reads `<uuid:N>` in first-appearance order. Without that folding the fixture differs on every run and `verify` can never pass.

`grammar` holds thirty-seven console lines the nineteen saves never use, each run twice: through `HandleSaveInvConsoleCommand` as usual, and through a copy of the handler's own `NDesk.Options` registrations, `InventoryArchiverModule.cs` 439–458 verbatim, so the parse's answer is recorded beside the command's. Every line names the parse's positional list, the delegate dictionary, the four positions the handler reads, the file name it resolved and any exception; the two runs must agree on the exception, and the oracle refuses the recording when they do not. The forms: both `--` pieces dropped and the first closing the options, `--` not feeding a value still waiting, `+` and `-` suffixes, `--home=` `--home:x` and `-h=x`, the `-` suffix on a `v != null` delegate storing `false` while the same suffix on a value-storing delegate leaves the key present with a null value, `-cv` bundling two flags, `-vh` giving `home` the next argument, `-hvalue` bundling a value inline, and the unregistered `-q`, `--nope`, `--nope+`, `-vq` and `--HOME`. A single-dash token whose first character the table does not register stays positional and is not a bundle error.

`crates/ferroan-scene/src/iar/save_replay.rs` replays all of it: `parse_save_iar` against every grammar line and `save_iar_command` against every case. Expected ids, paths and bodies are the record's, not values typed into the test.

`cargo xtask iar-save generate` rewrites this directory and `cargo xtask iar-save verify` requires the committed bytes. `cargo xtask iar-save crosscheck` is the other direction and needs a .NET SDK and a task-owned clone of the pin. The commands do not start a region. Ordinary tests do not start the oracle.