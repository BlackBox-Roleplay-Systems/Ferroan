# OAR object placement fixtures

Run `cargo xtask oar-objects generate` to write [load.json](../../fixtures/oar-objects/load.json). Run `cargo xtask oar-objects verify` to repeat the observations and require the same file. The runner builds the pinned `OpenSim.Region.CoreModules` from a clean scratch checkout at the revision in [REFERENCES.md](../../docs/REFERENCES.md). It does not start a region.

The oracle builds six objects with the pin's own `SceneObjectPart` and `SceneObjectGroup`, writes each with `SceneObjectSerializer.ToXml2Format`, and hands the resulting XML2 strings to the private `ArchiveReadRequest.LoadObjects` by reflection, on a `FixtureScene` over `Scene(RegionInfo)` — the constructor a bare region uses, which builds its own `SceneGraph` and `EventManager`. It reaches `LoadObjects` the way [oar-owners-oracle](../oar-owners-oracle/README.md) reaches `ModifySceneObject`. The request is built with the console constructor, `ArchiveReadRequest(Scene, string, Guid, options)`, on an empty file.

`DeleteAllSceneObjects` is not in `LoadObjects`; it is `DearchiveRegion`'s at 556, before the per-scene tail. The thirteen `LoadObjects` runs therefore do not clear: a non-merge load places over whatever the scene already holds, and the fixture records that, with `entityCount` and `seedSurvivors` the scene graph's own counts after the run. What the clear does to objects a scene already holds is [Q384](../../WORK_QUEUE.md)'s driver, not this row's.

The two cases whose member does not parse get a second observation, run through the caller the console uses. See [The abort, through `DearchiveRegion`](#the-abort-through-dearchiveregion) below.

## What the fixture can and cannot record

`SceneObjectGroup.ResetIDs` gives every part a fresh random uuid, so no recorded uuid repeats between two runs and none is comparable. What the fixture records instead is the pin's observable state with the random ids replaced by relations and by the ids the archive carried:

- `TaskInventoryItem.ResetIDs` stores the archived id in `OldItemID`, so `items[].oldItemId` maps a placed item back to the document it came from exactly, and `parentIsPartRoot` records that both of its parent ids are its part's new uuid.
- Parts carry no old uuid, so they map back by their order in `Parts`, which both readers produce from the same document. `archived` records what the pin's `FromXml2Format` read out of each document before any load touched it, so a reader that disagrees on order or count is visible rather than folded away.
- The counters are the pin's own. `ArchiveReadRequest`'s `m_log` is a static `DeferredLogger`, which binds to whatever `LoggerProvider.LoggerFactory` is when it first logs, so the tool sets a capturing factory before the first request and records the `[ARCHIVER]` lines verbatim in `logs`. `mergeskip` and `ignored` are read out of those lines, not computed. `ignored` is null when the pin wrote no line: `ignoredObjects` is a subtraction the pin computes in `int` and logs only when it is positive, so a `--mergeReplaceObjects` load leaves it unwritten rather than zero.
- `loaded` is not a log figure and could not be one. It is the length of the `List<SceneObjectGroup>` the pin's `LoadObjects` appended to at 784, inside the same `if` that increments `sceneObjectsLoadedCount` at 783 and that the tail's `Loaded` line at 791 states, so it is the pin's own count and not a re-derivation — and it survives an abort, where the throw leaves the loop before the tail and the pin writes no `Loaded` line at all while the object placed before it is still placed. Measured over the thirteen cases: the logged figure equals `loaded` on all eleven that reach the tail, and the two aborts carry no such line.
- `telehub.isAPlacedRoot` records the relation the fix-up produces without naming either random uuid.

The program prints every log category it saw to stderr, so a filter that matched nothing cannot pass quietly with every count null.

## The objects

`linkset` is a three-part linkset whose root carries a script and a notecard and whose third part carries a script owned by an account the grid does not know; `telehub`, `unknown-owner`, `north`, `west` and `centre` are single parts. The three placed apart are apart so that each placement rule has an object to act on: `centre` is away from the incoming region's centre and carries a rotation of its own, so the rotation branch composes rather than replaces; `north` is beyond a 128 m bounding cube and past a −100 m displacement; `west` is the one a −100 m displacement pushes out of the region.

## The cases

Thirteen. `plain` loads all six with no options over an empty scene. `rotation-90` and `rotation-bounding-displacement` cover the placement transform the row's `--rotation`, `--bounding-origin`/`--bounding-size` and `--displacement` options drive, the last with all three in one load. `bounding-cube-skips` and `displacement-clip` cover the two skips that cost one object and not the load. `merge-skip` and `merge-replace` cover `--merge` over an object the scene already holds, with and without `--mergeReplaceObjects`; `merge-replace` is the case where the pin's `ignoredObjects` subtraction goes negative. `merge-duplicate-archived-id` loads one document twice under `--merge`, which separates the collision test — it reads the archived id — from the placement key, which is the new one. `telehub` and `telehub-missing` cover the fix-up at 764–777 and the tail's zero-and-clear at 804–808. `unknown-owner` covers an owner, a creator and a last owner the target grid does not know. `unreadable-in-the-middle` and `unreadable-under-merge` put a member `FromXml2Format` answers no group for between two readable ones, which is the path where the pin dereferences the null and the load ends with what was placed staying placed.

The owner rewrite's own services are the ones [oar-owners-oracle](../oar-owners-oracle/README.md) registers: a user account service holding three accounts in `scope`, a groups module holding one group, and a user management module. The three strangers the fixture names are deliberately absent, so an object they own is an owner the grid does not know.

## The abort, through `DearchiveRegion`

The throw an unreadable member produces is caught by `DearchiveRegion`, not by `LoadObjects`, and a `LoadObjects` run therefore records the exception and not the text the load reports. Calling `LoadObjects` directly and composing the prefix around the recorded message would compare Ferroan against a literal copied out of its own source, so the two abort cases get a second observation that runs the real caller.

The same members are written into an archive with the pin's own `TarArchiveWriter` — a single-region `archive.xml` control file, then one `objects/` entry per member, the unreadable one holding the bytes the fixture already records as `unreadableXml` — and handed to the `ArchiveReadRequest(Scene, Stream, Guid, options)` constructor that `ArchiverModule.DearchiveRegion(Stream, Guid, options)` uses. `DearchiveRegion(false)` then runs; the argument is false because the script start is a `WorkManager` thread this tool must not leave running, and it sits after the catch, so nothing the abort decides is skipped by it.

`GetRegionFromPath` (`DearchiveScenesGroup.cs` 195–226, its single-region branch 200–205) hands every member to the one scene when the control file has no `row` element, taking that scene from `m_newId2region`, which `SetSimulatorScenes` (163–184) fills from `SceneManager.Instance`. The scene is therefore registered for the run and taken out of that list again afterwards by region id alone, through the private field, because `SceneManager.CloseScene` would also run `Scene.Close`.

What the fixture records for those two cases, under `expected.dearchive`:

- `logs`, every `[ARCHIVER]` line the run wrote in order, and `catchLog`, the catch's own line at `ArchiveReadRequest.cs` 572 verbatim. That is the text the Rust abort assertion compares against, so neither its prefix nor its message is composed in the test.
- `errorMessage`, what the catch appended to `m_errorMessage` (573), a protected field with no accessor and so read by reflection.
- `oarFileLoaded`, the `TriggerOarFileLoaded` (574) the catch fires: one, carrying an empty scene list and that same message.
- `entitiesAfter`, what the scene holds afterwards — the member placed before the throw, which the abort leaves in place — and `tailRan`, false, because an abort never reaches the tail's `Loaded` line at 791.
- `calls`, the owner rewrite's lookups, which are the thirteen-run's own for the same case: the abort stops after a real placement rather than instead of one.
- `controlFile` and `entries`, the archive as written, so a reader can see what produced the lines.

The non-merge run's logs also carry the pin's "Clearing all existing scene objects" at 555, which the `LoadObjects` runs do not. That scene starts empty, so what the clear does to objects a scene already holds is still unrecorded and still [Q384](../../WORK_QUEUE.md)'s.

`cargo test -p ferroan-scene oar::objects` reads the same documents with Ferroan's reader, runs `load_oar_objects` over them, folds the ids through `OarObject::archived_root` and the recorded `oldItemId`, and compares every position, rotation, owner field, link number and count against this file.
