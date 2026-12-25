# Attachments

The output of [tools/attachments-oracle](../../tools/attachments-oracle/README.md)
on Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`: the configuration verdicts
and the gate's inputs Q571b compares against, the report formats the
attachments console commands print, the three other commands' verdicts, the
detach outcomes and save-queue close outcomes Q571d compares against, the
attach outcomes Q571c compares against, the exit outcomes Q571h compares
against and the crossing outcomes Q571i compares against in both directions,
recorded from a real Scene. The stack is
.NET 10 (no patch recorded, see below), Nini 0.9.2.16 and OpenMetaverse 1.2.9;
the first lines of every file record the pin, the packages, the recording host's
culture, the cited sources and the sender. The first three files record no
runtime line: no verdict consults a runtime table, so a .NET 10 patch change
alters no byte and `verify` stays green across one. `detach.txt` does consult a
clock and says so in its own header; what it records of the clock is a whole
number of seconds and a comparison against a fixed instant, never an absolute
time. `attach.txt`, `exit.txt` and `crossing.txt` record none: the save queue is
read as present or absent and not as a deadline, and what they cannot record —
the take refusal, the private-HUD kill, `RemoveClient`'s own kill of the leaver —
their own `harness` lines say why. `crossing.txt` adds one of its own: the two
ids the scene seeds at random reach the file by role and by presence instead.

`config.txt` holds one block per variant — sixteen in all: fourteen synthetic
and the two shipped runs, `shipped-section` on the `[Attachments]` block
extracted from the pin's `RegionServerDefaults.ini` (1128–1137) and
`shipped-master` on the whole file. Each block carries the escaped `section`
text the pinned `Initialise` ran on and the `read` lines out of it:
`read enabled` and `read wear-replaces-all`, each `true`, `false`,
`section-absent` (the else branch's `Enabled = true` with no read at all, a
missing or wrongly cased section) or `threw ArgumentException`, the throw's own
`message` line following it. A read the sequence never reached — after an
`Enabled` throw the wear read does not run — records `not-read`. Two header
lines describe the shipped runs. Below the blocks, the gate's inputs: one
`inventory-access` line per source — `shipped-standalone` carrying
`BasicInventoryAccessModule` (`Standalone.ini` 22, quoted in the file) and
`shipped-master` carrying no value, which is the empty string the master's
absent key reads as — and the `gate-warning` line, the text `RegionLoaded` (119)
logs when the scene holds no inventory-access module, typo included.

`report.txt` records the formats first, then the cases. The `enum` lines are
the pinned `AttachmentPoint` `ToString` per defined value, 0 through 55; the
two duplicated values appear once per member with the one name each resolves
to (`40` `Center`, `55` `HindRightFoot`), and the pin's own typos
(`LefHandRing1` 41, `HIndLeftFoot` 54) are reproduced, not corrected. The
`enum-overflow` lines prove the underlying type is a byte: 256 answers
`Default`, 300 answers `TailTip` (44), and 100, 200 and 255 answer their own
numbers. The `uuid` and `vec3` lines are the pinned OpenMetaverse `ToString`
answers for the fixture's ids and positions — the report's Item ID, From Item
ID and Position rows are those texts. The `cdl-temporary` and `cdl-from-item`
lines are the pin's `ConsoleDisplayList` over the row sets both branches
build, at the fixture's indent of 2. The texts the assembly writes — the
per-presence header's prefix, the eight row keys, the total line's template and
the all-avatars walk's own header (214) — are the pin's own literals read out
of the embedded `AttachmentsModule.cs`, not typed into the oracle; what the
oracle transcribes is the order and the branches around them.
Then seven `case` blocks, each the `cmd`
words and the single `output` text the handler assembled — the all-avatars
walk, the two named spellings, the named miss and child (the empty output the
pin still sends), the one-name usage and the extras-ignored name pair. Newlines
are escaped as `\n`, as everywhere here.

`commands.txt` records the four registrations — one `register` line each,
`<Module> shared=<b> words=<…> shorthelp=<…> longhelp=<…> descriptivehelp=<…>`,
the strings read out of the pin's `AddCommand` calls
(`RegionLoaded` 123–150; the two scene calls carry no shared flag, so their
`shared=false` is the `SceneBase` overload's default at 531–593, the one
field not read off `AttachmentsModule.cs`), newlines escaped — and sixteen
`case` blocks in one session, so the state carries across cases as it does at
the pin. Each block carries the `cmd` words, every `out` line the command sent
(the status command's two; the refusals and the four success outputs the pin's
own literals and interpolated templates, read out of the handler bodies the
sender transcribes around them, their holes filled from the session's state by
name), the `level` it left
and `extra-absent` or
`extra <key> <value>` for the store it left. The header lines document the
region console's invoker UUID and that every verdict is over the words after
the registered ones.

`detach.txt` records the Q571d round: twelve cases, one fresh Scene each, over
the pin's own `AttachmentsModule`, `BasicInventoryAccessModule` and
`AvatarFactoryModule` set up the way the pin's own `AttachmentCameraTests`
(55–80) sets them up. Two `warning` header lines carry the save queue's two
close-out templates verbatim out of the embedded `AvatarFactoryModule.cs`, hole
`{AgentId}` included, because the oracle captures no log output; fourteen
`harness` lines then say what drives each case and what it deliberately does not
record. Each `case` block opens with `wear`, `call`, `enabled`, `attached`,
`group`, `prim-count`, `worn-point` and `asked-local-id`, then whatever the case
adds — `drop-position` and `drop-rotation` for the two positioned forms, `actor`
for the mismatch, `rez-handler false` for the rez refusal — and then a `before`
and an `after` side read off the pin's own objects around the call: the group's
`position` and `rotation`, `is-attachment`, one `shape-state` line per part keyed
by that part's UUID, `last-attach-point`, `from-item-id`, `attached-avatar`,
`attachment-count`, the `appearance` count and its `appearance-entry` lines,
`perms-mask`, `perms-granter`, `group-changed` and `save-queue`. The `after` side
adds `save-deadline-seconds` when an entry is present, `rezzed stamped` or
`rezzed not-stamped`, the `sends` and their `send <i> <kind> <arg>` lines in
order, the `deletes` and their `delete <i> agent <uuid> items <n>
items-are-from-item <b>` lines, and `write`, which names the avatar-service
write the call reached and is followed by a `message` line only if the call
threw — none of the twelve does at this pin.

Three of the twelve are the save-queue cases, and they carry no group state
lines: `invokes`, `presence-gone`, `entry-removed-by` and `warning-witness` say
which private path ran, whether the presence was gone when it ran, who took the
entry out of the queue and which of the two header warnings is the witness for
the branch that state forces. `write` reports the avatar-service write and not
the invoked method's return, because `FlushAppearanceSaveOnClose` returns
normally on its own loss leg (136–142) and `SaveAppearance` on its own
(891–901). The scene registers no avatar-service module, so the harness installs
a recording `IAvatarService` in `Scene.m_AvatarService` (346): both no-presence
cases then read `write not-attempted` by measurement and not by inference, and
the flushed one reads `write completed` with the call observed.

`attach.txt` records the Q571c round: sixteen cases, one fresh Scene each, over
the same three modules and the same stack, driven by the pin's own private
`Client_OnObjectAttach` (1454–1503) reached by reflection because the module keeps
it private. Each `case` block opens with `wear`, `call`, `enabled`, `actor`,
`pre`, `asked-point`, `append`, `pre-worn`, `wear-replaces-all`,
`asked-local-id`, `group` and `prim-count`, and then a `before` and an `after`
side read off the pin's own objects around the call: the group's
`is-attachment`, `shape-state`, `last-attach-point`, `attached-pos`, `parent-id`,
`group-position` and `from-item-id`, the wearer's `attachment-count`, the
`appearance` count and its `appearance-entry` lines, and `save-queue`; then
`alerts` and their `alert <text>` lines, `kills` and their `kill <ordinal>`
lines, and `deletes`. No local id reaches the file, for the reason the round
below gives: the parent 1144 writes is `zero`, `own` or `other` and the kills are
ordinals, because the counter is seeded from `Random.Shared`.

Three things the round cannot record, and its own `harness` lines say so. The
take refusal at 1479–1483 and the alert it sends never run, because
`m_scene.Permissions` is a `ScenePermissions` whose `CanTakeObject`
(`Scene.Permissions.cs` 323–340) is an event fan-out that answers true with no
handler subscribed and `SetupSceneModules` installs no permissions module, so
`PermissionsModule`'s own `CanTakeObject` (1964–2003) and its `IsAttachment` arm
(1973–1975) are never reached and an already-worn group meets 684's duplicate
test instead — which is what `attach-refusal-duplicate-worn-group` records, and
what `attach-actor-other-wears-the-group` records from the other side. The
private-HUD kill (1164–1168) is not witnessed either: `ForEachClient` is
`m_clientManager.ForEach` (`Scene.cs` 5957–5960) and the manager holds the client
`IntroduceClientToScene` registered during the emulated login, while the rig wraps
its recording proxy onto `presence.ControllingClient` afterwards, so the loop
yields the pin's original test client; a case at `HUDCenter2` recorded zero kills
and was dropped. And the offset the point chain resolves is not observable,
because `before attached-pos` is `0 0 0` in every case — nothing on the rig's
path leaves a non-zero `AttachedPos` before the call — so 628, 637–640 and
644–647 are indistinguishable in the recording.

One case records the reference exceeding its own bound.
`attach-bound-temp-at-point-exceeds-38` pre-wears thirty-eight temp groups at
Chest and asks for Chest with `wear-replaces-all on`: 703 subtracts the
wear-replace set and reads 38 − 38, 720 lifts none of them because a temp group
carries no item id, and the wearer ends at 39 against
`Constants.MaxAgentAttachments` of 38. `attach-bound-wear-replace-frees-a-slot`,
whose thirty-eight all carry one, ends at 1 from the same start, and the
`wear-replaces-all` pair — two groups at the point, one carrying an item id —
reads 1 with the option on and 2 with it off.
[TB408](../../docs/tranquillity-bugs/tb408-a-temp-attachment-at-the-point-is-counted-but-not-lifted.md)
names the bug. The Rust side refuses the thirty-ninth, and
`the_attach_outcomes_match_the_attach_oracle` asserts the fixture's 39 against
that refusal rather than comparing it.

`exit.txt` records the Q571h round: six cases, one fresh Scene each, over the
same three modules, the same stack and the same two-prim linkset the detach
round wears. Each `case` block opens with `wear`, `call`, `point`, `hide`,
`enabled`, `attached`, `group`, `prim-count` and `witnesses`, then a `before`
side and an `after` side read off the pin's own objects around the call: the
group's `is-attachment` and `attached-avatar`, the wearer's `attachment-count`,
the appearance record's `appearance` count and its `appearance-entry` lines,
`group-changed` and `save-queue`, and on the after side `is-deleted` and
`group-gone` as well. The near hop adds `parcel-match` between the two
presences. Then `threw`, and one block per client — `kills` with their
`kill-entry` lines, `entity-updates` with their `entity-update-entry` lines, and
on the wearer the `inventory-updates` and `inventory-update-entry` lines — and
finally the three inventory-service calls `get-item`, `asset-store` and
`update-item` with their counts and their `*-entry` lines.

Four exits over those six cases: a logout derez at Chest and at the private HUD
point 31, an inventory detach on a worn group and on a temp one whose
`FromItemID` is nil, and a far and a near hop. The rig calls `DeRezAttachments`
(546) itself, which is what `Scene.RemoveClient` raises at 4083, and runs
nothing of `RemoveClient` around it: the kill of the leaver's own local id at
4085–4091 goes out through `ForEachClient` while the presence is still in the
graph, so it is not in the recording and no case's kill list carries it. The rig
copies the wearer's private `m_currentParcelUUID` onto the second presence in
the near case, because 7601 compares the two and the property setter (203–230)
both clears the hide flag back to what the land says and fires `ParcelCrossCheck`
(7415), whose own kills would land in the recording.

One key is recorded by fact and not by value: the stored asset's `data` is
`none`, `group` or `not-group` plus its part count, and never its byte length.
`SceneObjectSerializer` names every part under the local id the scene's counter
handed out (`Scene.cs` 870, seeded from `Random.Shared`), so the length moves
between two runs of one rig and the digest would never verify; the group element
and the part count are what tell a stored linkset from a stored single prim and
from no data at all.

`crossing.txt` records the Q571i round: seven cases in two directions over two
real test scenes on the detach round's stack. The two sender cases run the
pin's own `CopyAttachments` sender (315–345) over the `AgentData`
`ScenePresence.CopyTo` (5204) fills and calls it with at 5269, and record what
it leaves and what `Pack` then writes; each also records `originals-intact`,
the clone leaving the wearer's own groups untouched, and `in-transit`, the
pin's script-state list. The five receiver cases run the whole landing chain
`IncomingAttechments` (3217–3230), `HandleIncomingAttachments` (3147–3172),
`AddSceneObject` and `AttachObject` with `DeleteAttachmentsFromScene`
(576–593) ahead, over batches that arrive clean, replace an old dress, carry
another owner's group, carry nothing but that group, and whose first `sog` will
not decode. The destination rig carries the pin's own `EntityTransferModule`
under its config key, because `IncomingAttechments` does not null-check
`Scene.EntityTransferModule` and the property is only assigned from
`SetModuleInterfaces`; a stand-in `IScriptModule` registered on the source
scene the way the pin's own `ForeignObjectExperienceLinkTests` register
stand-ins gives `GetStateSnapshot` a state to see, and the destination holds no
engine, so `SetState`'s no-engine return (540–556) is what `dest-engines`
measures. The two owner-filter cases fabricate their batch the way
`ForeignObjectExperienceLinkTests` 283–293 does — the sender only ever copies
the wearer's own dress — with the sender's own three clone writes (327–331),
and still run it through `Pack`, JSON and `Unpack`, so every receiver case
consumes wire bytes; the undecodable case corrupts the first entry's `sog` in
the parsed wire and lets `Unpack` meet it. Each receiver block records the
destination's start (`dest-worn`, plus `old-group` where the case wears one),
the unpack census (`unpack`, `unpacked`, `dest-engines`), what the update
carries (`sends`, `delete-inventory`, `save-queue`), what `Incoming` admitted
in order, `got-attachments-data`, `attachment-count`, and per landed row the
owner, presence and the `landed-detail` reads — `is-attachment`, `point`,
`attached-pos`, `group-position`, `parent` by role, `temp` and the `from-item`
pair — ending with `old-removed` where the case removes an old dress. No local
id is a fixture value, so the parent a landing writes is `zero`, `own` or
`other` and the `FromItemID` the copy path stamps is `set` or `zero`; the
landed `group-position` is the pin's getter answering the wearer's position,
not the field underneath it
([docs/found/Q571i.md](../../docs/found/Q571i.md)).

Values the pin generates at random are recorded by role and never as values.
The wear's own inventory item comes from `InventoryAccessModule.CreateItemForObject`
(722–889) with `UUID.Random()` and a wall-clock date (879–886), so `FromItemID`
and everything derived from it — the appearance entry's item id, the delete's
argument, the send's — is `set` or `zero` and `from-item` or `other`; the scene's
local ids come off a counter its constructor seeds from `Random.Shared`
(`Scene.cs` 870), so `asked-local-id` is `own` or `miss`, the parent `attach.txt`
reads at 1144 is `zero`, `own` or `other`, and its `kill` lines are ordinals. The
ids that *are*
fixture values are the region's, the two agents', the script item's and its
asset's, and the group's own two part UUIDs, which `SceneHelpers.CreateSceneObject`
(718–735) derives from the tail the round passes. Floats are invariant `R`, so
the `env culture` line documents the first three files and not the four scene
rounds, and the
appearance entries and the `shape-state` lines are sorted by the key they carry
rather than by a dictionary's or an array's order.

`config-digest.txt`, `report-digest.txt`, `commands-digest.txt`,
`detach-digest.txt`, `attach-digest.txt`, `exit-digest.txt` and
`crossing-digest.txt` are the lowercase hex SHA-256 of each file's text plus a
newline. The first three files record no runtime line on purpose, and
regenerating over the committed files leaves `git status` clean; `detach.txt`,
`attach.txt`, `exit.txt` and `crossing.txt` are reproducible for the reasons
their own headers give, and `verify` — which re-renders them and compares bytes
— is the measure.

The Rust side compares against these files, never a Ferroan round trip.
`attachments_verdicts_match_the_attachments_oracle` in
`crates/ferroan-region/src/config.rs` runs every resolvable block through the
`[Attachments]` resolver and compares both reads verdict for verdict, requires
the resolver to stop startup where the pin threw, requires the shipped section
to resolve with the section's own values, asserts the gate's input reads and
verdicts for both shipped sources and the quoted spelling, asserts the
`gate-warning` is the port's constant, and skips exactly one variant —
`shipped-master`, which carries no section text, only the marker — so nothing
the pin recorded goes unchecked.
`the_attachments_report_matches_the_report_oracle` in
`crates/ferroan-scene/src/frame/tests/attachments.rs` seats the
fixture's presences over the fixture's groups at the fixture's local ids and runs every case through the
frame's own handler, comparing the recorded output byte for byte; the same
test compares the uuid, vec3 and console-list lines against the ported
formatters. `the_attachments_commands_match_the_commands_oracle` in the same
file runs the sixteen cases in the fixture's order through the frame's doors
and compares the outputs, the level and the store each left.
`the_point_table_answers_every_recorded_value` and
`the_warning_and_the_registrations_are_the_pins_verbatim` in
`crates/ferroan-scene/src/attachments.rs` compare the point table and the
registration strings against these files.
`the_detach_outcomes_match_the_detach_oracle` in
`crates/ferroan-scene/src/frame/tests/detach.rs` runs the twelve detach cases in
the fixture's order through the frame's own doors and compares every key the
row's behaviour reaches, naming the four the recording carries and that side
cannot read in `DETACH_SKIPPED` with their reasons.
`the_attach_outcomes_match_the_attach_oracle` in
`crates/ferroan-scene/src/frame/tests/attach.rs` does the same for the sixteen
attach cases: it drives each from the fixture's own `wear`, `pre`, `enabled`,
`actor`, `asked-point`, `asked-local-id`, `pre-worn` and `wear-replaces-all`
lines rather than from literals, compares the five keys this side can answer,
names the eleven it cannot in `ATTACH_SKIPPED` with their reasons, names the one
case it does not drive in `ATTACH_UNDRIVEN`, and asserts the fixture's 39 against
Ferroan's refusal of the thirty-ninth rather than comparing it.
`the_exit_outcomes_match_the_exit_oracle` in
`crates/ferroan-scene/src/frame/tests/attachment_save.rs` does the same for the
six exit cases: it drives each from the fixture's own `wear`, `call`, `point`
and `hide` lines, compares the kill and entity-update rows of both clients, the
three write counts against the jobs the exit posted, and the group's and the
wearer's state, names the thirteen keys the recording carries and that side
cannot read in `EXIT_SKIPPED` with their reasons, holds the two hop cases'
second kill list to the pin's rows plus the one the frame's own `known_by` loop
adds, and asserts the pin's leftover attachment flag on a deleted group against
Ferroan's retired registry rather than comparing it. These three assert the
fixture's case count and its key coverage in both directions, so a growing
fixture cannot slip past a shrinking comparison.
`the_crossing_outcomes_match_the_crossing_oracle` in
`crates/ferroan-scene/src/frame/tests/crossing_attachments.rs` does the same
for the seven crossing cases: it runs them in the fixture's order through the
frame's own doors in both directions — the undecodable one meeting the port's
per-element refusal where the pin threw the whole batch — compares the ten keys
this side can answer, and names the thirteen the recording carries and that
side cannot read in `CROSS_SKIPPED` with their reasons.
`the_attachment_leg_matches_the_crossing_oracle` in
`crates/ferroan-region/src/simulation_client.rs` compares the wire half of the
same recording over the two sender cases: the `attach_objects` slot, each
entry's key list after the pin's default drop, the markers, the round trip and
the wire-key delta between the fixture's two. The findings these rows recorded
are [docs/found/Q571b.md](../../docs/found/Q571b.md),
[docs/found/Q571d.md](../../docs/found/Q571d.md),
[docs/found/Q571c.md](../../docs/found/Q571c.md),
[docs/found/Q571h.md](../../docs/found/Q571h.md) and
[docs/found/Q571i.md](../../docs/found/Q571i.md).
