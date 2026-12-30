# The temporary-object judgement a viewer on both servers gets

`judgement.json` is what `xtask/src/temp_objects.rs` published from a live grid
run of `cargo xtask live run temp-objects grid` against the pinned C# region on
29 December 2026, at OpenSim-NGC/OpenSim-Tranquillity
`7dbaf74dd6d4c520d31875b7e37a31fade29323a` (Pin10). It is the wire half of
[Q849](../../docs/testing/entries/honest-status/076-the-temporary-object-recording-witnesses-the-sweep-and-not-the-wire-q849.md):
that row's `observations.json` records what the pin's sweep *decides* over an
in-memory scene, and this file records what a viewer on a running region is
*told* about the decision, on two circuits at once. The Ferroan arm of the same
scenario judges its own run and requires this document to be equal to its own,
so a divergence between the two servers is a refusal naming the line rather than
a pair of files to read by eye. That arm has run: on 29 December 2026, against a
Ferroan home region and a C# neighbour, it printed `the first box died inside the
pin's window on both viewers, the second survived with its flag taken off, and
the judgement matches the C# fixture`, so this document is a comparison of two
regions and not a description of one.

Two viewers are logged into the one region. The estate owner rezzes two boxes
and marks the second one temporary first and the first one second with the
viewer's `ObjectFlagUpdate`, then takes the flag off the second again; a second
viewer records its own kill of the first. The cleared box's deadline therefore
falls before the killed box's, so a server that echoes the clear but still
deletes the cleared box on its old deadline does so inside the watched window
rather than at a sweep after the observation has ended.
The run's own lines, verbatim:

```
temp-objects: two boxes marked temporary, the second's flag taken off and the first killed on the owner's circuit within the sweep wait
live: run passed
temp-objects: 541 datagram(s) in the capture, the first box took 2 kill datagram(s) on owner, 2 kill datagram(s) on chat; judgement in <run>/temp-objects/judgement.json
capture: 541 udp, 4 http, check passed, redact passed, replay passed
```

The pass line names one kill figure per viewer rather than one figure under a
claim about every viewer, because the two circuits are counted separately and
`first_died_on_every_viewer` only asks that each is over zero. A run whose
circuits disagreed would otherwise have printed the owner's count as the second
viewer's, in the one line two documents quote as the run's evidence.

The pass line is written only after the measured document passes `acceptance`
— the row's own conditions checked on this run's verdict: both boxes marked
temporary, the first killed inside the window on both viewers and in the
capture, the second survived with its flag taken off and still answering, the
order flag-before-kill, and the two clocks agreeing — and a document that meets
none of them is refused with the unmet conditions named. The Ferroan arm
requires equality with the fixture and the same conditions, so a fixture
regenerated from a failing run cannot make both arms agree on a verdict the row
does not claim.

The window a kill is judged inside is derived from the pin and travels with the
document, so a reader can check the figure without the source: `ResetExpire`
adds exactly 60 s (`SceneObjectPart.cs` 2153-2156), and the sweep is gated on
`Frame % m_update_temp_cleaning == 0` (`Scene.cs` 1857) at the shipped 180
frames (`Scene.cs` 391, `RegionServerDefaults.ini` 258) over `FrameTime` 0.0909
(`RegionServerDefaults.ini` 204), which is 16.362 s. A kill between 60 000 and
76 362 ms after its own flag packet is `in-window`; anywhere else is reported as
outside that range and is not folded into a verdict. Two readings of it are
taken and must agree — the bot's own `Instant` from the object's temporary bit
going on to the arrival of the first `KillObject` on its circuit, and the
capture's `time_ms` over the same pair — because one reading is not an
agreement, and two viewer rows are the bot's clock hearing itself twice: an
object whose kill time was judged needs the capture's interval beside it, and a
run whose capture read nothing publishes no agreement, however many viewer rows
agree with each other (`capture_beside_every_judgement`). In this run both gave
72 081 ms from the bot and the same window from the capture, and
`time_agrees` is true.

**The document carries no identity and no elapsed figure**, which is what makes
the two legs comparable at all: no local id, no uuid, no address, no session id,
and no millisecond reading anywhere in it. An object is named by the key the
scenario gave it, a viewer by its role, a time by the window category it falls
in, and a kill by how many datagrams carried it. A unit test
(`the_published_document_carries_no_identity`) fails if any of those reappears,
and it is written against the figures a real run produced rather than against
invented ones.

Three things this file does not witness, each because the run cannot reach them
rather than because they were left out. **The scripts**: the pin's delete
forwards with `removeScripts: true` and runs `RemoveScriptInstances`
(`SceneObjectGroup.Inventory.cs` 87-91), and no viewer is told about a script
instance, so nothing here is evidence about one — Q849's row names that gap and
no row here closes it. **The two regions' bytes**: the comparison is over the
judgement, not over the captures, and the capture's own check, redaction and
replay are run beside it as every grid arm's are. **A judgement the captures
cannot decide**: the surviving box was never killed, so it has no kill time, and
`verdict.unjudged` names `b.owner.time` and `b.chat.time` rather than passing a
figure that was never taken. That is the honest reading of a box that stayed
alive, and it is why `unjudged` is not empty in a run that passed.

The kill counts are the pin's own and are recorded as measured rather than
assumed: two `KillObject` datagrams per viewer, four naming the object in the
region's capture, against `SceneObjectGroup.DeleteGroupFromScene`
(`SceneObjectGroup.cs` 3014-3052) sending one immediate `SendKillObject` per
presence and a delayed `SendEntityUpdate(…, PrimUpdateFlags.Kill)` beside it. A
run regenerating this file that finds a different count is reporting a
difference between the two servers, and the comparator is the thing that should
say so. The Ferroan run found the same four, so the count is a fact about the
wire rather than about one region.

Three figures differ between the two runs and are deliberately not on the
compared axis, which is what the run above shows the omissions are for. The
elapsed figure is 72 081 ms on C# and 72 821 ms on Ferroan: both inside the
window, and a difference of 740 ms is one region's frame timing and not a
difference between the servers. The capture holds 541 datagrams on C# and 1484
on Ferroan, and its size is likewise a measurement of one region's traffic. Both
viewers' rows name one local id per box on each run, 627593489 and 627593490 on
the Ferroan one, which is `SceneBase.AllocateLocalId`'s scene-wide counter seen
rather than assumed. What the comparison does put on the axis is every category
and every count that is a decision rather than a duration: the flag words, the
surviving box's answer, both viewers' kill counts, the capture's four
`KillObject` datagrams, the order, and the two window bounds with their C#
citations.

To regenerate: run `cargo xtask live run temp-objects grid` (no `--region`),
then copy `<run>/temp-objects/judgement.json` here. The Ferroan arm reads it
back from `fixtures/temp-objects-live/` and refuses on any difference. Stability
was witnessed four times rather than assumed. A second C# run on 29 December
2026, taken after the comparator's pass line and test fixture were corrected,
published a document byte-identical to the one committed here, and the Ferroan
run beside it matched it. A third, taken the same day after this scenario's
report line was corrected to name only what the scenario enforces, published a
document byte-identical again, and the Ferroan run beside it printed the same
match. A fourth attempt, taken the same day after the independent review's five
corrections, failed on both server stacks with one word between them — the bot's
echo matcher took a word that did not carry the bit the edit asked for as the
edit's answer, a defect recorded in
[docs/found/Q892.md](../../docs/found/Q892.md) — and the run after that fix
published a byte-identical document again, with the Ferroan run beside it
printing the same match. The lines quoted above and every run-specific figure
in this file are from that last paired pair of runs and are not stitched across
the attempts.