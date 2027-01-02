A viewer asking for a landmark teleport, or for a region's handle to put on its map, is
witnessed against the pinned handler's own answer to each answer a service can give it, and
not against a viewer. Q949 closes the half Q916 left open: Q916's rows said what the viewer
was told and not which service answer produced it, so the replay took its input from the
expected reply and a port could agree with the recording without ever asking a service.
[fixtures/landmark/round.json](../../../../fixtures/landmark/round.json)'s `lookupOutcomes`
section holds 28 cases, each carrying the answers it arranges — the asset, the
user-asset-server asset, the grid row, the grid user and, on the two rows that leave the
region, the destination leg's `GetRegionByPosition`, each of found, absent, null, of
another type, malformed or throwing — beside what the pinned handler then did, and
`crates/ferroan-client/src/lookup_outcome_replay.rs` drives all 28 back through the real
`handle` over the same two doors, 23 of them through `TeleportLandmarkRequest` (65), eight of
those the nil-`LandmarkID` home request, and five through `RegionHandleRequest` (309), with
the lookup input taken from the recorded answer alone. The outcomes are six replies, 12
failure sentences and ten silences. **No human has teleported to a landmark or opened a world
map on this branch, no live grid has run and no two-server compare has been made**, as
[AGENTS.md](../../../../AGENTS.md) §7 requires, and those three stay recorded as pending and
not passed.

The recording's rig is the first witness and it is the pin's code and not a description of
it: a real `LLClientView` over a `TestLLUDPServer` that is never started, on a `SceneHelpers`
scene carrying the pin's own `EntityTransferModule`, `ServiceThrottleModule` and
`LocalSimulationConnectorModule`, both viewers announced through the scene's `EventManager`,
which is what subscribes the two modules' `OnNewClient`; the request enters at
`LLClientView.ProcessInPacket` so the dispatch is the server's own — 65 is `Async` and runs on
the client's `m_asyncPacketProcess`, 309 is synchronous and queues on the throttle module's
engine — and the answer is read off that server's outbox with the throttle category the
pinned send path chose, beside the calls the three services actually received. Each case is
settled in two waits on the engine the packet's own work runs on: the queue first waited down to
nothing, then a sentinel queued behind it and waited on, because a sentinel that never fires is
the difference between a measured silence and a job still running. The order is the point.
`QueueJob` spawns a second worker while the thread count is below both the concurrency and the
queue length, and the throttle module's engine runs two where the client's runs one, so a sentinel
queued behind the pin's own job on door 309 can be taken by that second worker and fire before the
job has run. Queued behind an empty queue it cannot: the spawn condition fails and the worker that
exists takes the sentinel after the job it was already running. What the rig cannot see is in the
fixture's `method` field and in `LookupOutcomes.cs`'s file header: the MTU split, the sequence
number and the appended acks, which are inside the `LLUDPServer.SendPacket` the override replaces;
the cross-region leg past `TeleportAgentToDifferentRegion`'s first guard (795-816), which needs a
destination search, a caps URL and a second region; and the pin's log lines, `JobEngine`'s own
"Job ... failed" line being the one that would name a swallowed throw and the call log carrying
that instead.

Two of the replay's seven disclosures are the ones a reader should reach for first, and the
rest are named with their row or their reason in the module's own header. **The cross-region
leg.** ferroan-client holds no region directory, so the hop's leg stands in for `locate` with
three parts that are the region's and none of them a restatement: `destination_corner` reduces
the handle and the position as `EntityTransferModule.GetTeleportDestinationRegion` (847-876)
does, so the call logged is the call production would log; `answer.position` is the recording's
own answer to that call and not a conclusion drawn from the call's shape; and
`report_unknown_region` is the region's miss branch, so the failure and the offline tile are
the two packets production sends and not two the replay builds to match what the recording
happened to hold. The first recording carried that leg's arguments and not its answer, which
is what let a hop that stopped sending the tile pass; `position` is now a field on every case
and null on all 28. Sharing the helper is not witnessing the call that makes it, and the
region's own copy of that call is witnessed by the region's tests and not by these five: the
second control below is that. What cases 2 and 19 still cannot witness is the reply a **row** would
bring — the directory read and the second live region behind it. **The scene.** `mod frame;`
is private to the crate, so the
scene is a stub and `flatten_look` is restated beside it — and that restatement is witnessed
rather than assumed by the two look-at rows, home's `[0,1,0.5]` arriving as `0,1,0` and every
landmark row's `[0,0,0]` arriving as `1,0,0`, either of which a stub that dropped the fold
would answer differently.

**A throwing service is silence, and the call log is what tells it from a guard.** Neither
`HandleTeleportLandmarkRequest` nor `RequestTeleportLandmark` catches, so the exception leaves
the handler and `JobEngine.ProcessRequests` (246-252) catches it, logs it and carries on. Four
of the 28 rows throw a service and three answer nothing at all; the fourth,
`landmark-grid-throws`, throws on the destination read and so answers its asset first and
leaves one command on the seat. A guard the handler took on its own produces the same silence,
which is why every case records the calls and not only the packets, and why the replay asserts
the seat's served count per case and not only that nothing went out. On the Ferroan side those
four rows' unwinding is contained by tokio's own task harness rather than by production: the
panic is caught in the spawned read, the future is dropped so the seat's slot frees, and the
panic is stored in a `JoinHandle` the spawn site discards, so the four print on stderr and
reach no readout. Production answers those four with a `Failed` variant instead, and the two
fault conditions are kept distinct in the case verdicts and not folded into one: `Leg::read`
takes which reading to answer, `gap` names the rows the two tell apart, and each has its own
witness — the pin's against its own row and production's against the twin row's recording.
Production's reading differs on the wire for three of the four, each answering the sentence
its twin recorded, and on the seat for all four, because a caught error reaches the seat and
is answered and an unwound leg never was. `map-grid-throws` is the one whose wire production
matches: the map door answers silence for anything but a handle that is not zero, so its
`Failed` is the silence the pin left.

**The battery.** Thirteen mutations ran, one edit each, over the replay module alone, each
beside a baseline that was green immediately before it, so no mutation could redden an
already-red test and be counted a kill; every one reddened, and each run's whole output is
kept under the ignored `.scratch/` so the panic's own message is read and not only its verdict.
The inverted look-at fold reddened on `landmark-here` packet 1, the recorded `0,1,0` against
the circuit's `0,0,0`. Zeroing the grid row's rectangle reddened on
`landmark-offset-not-position` packet 1, the recorded 138.0 east against the circuit's 10.0:
the compare refused, `unwrap_or` kept the landmark's own position and the viewer landed 128
metres west. That one is not planted after the fact but is the defect the replay's first run
found, a stub answering the row with zeros, and it is why the row's rectangle is recorded.
Making a throwing leg answer null reddened on `landmark-asset-throws`, "the seat answered" and
"the pin left 0 packet(s) and the circuit left 1", in both tests at once. Taking the second
landmark command off the `landmark-grid-throws` row reddened on "which the recording's own
rule agrees with", and in the throw test with it. Cutting the hop's corner to the metre
instead of to the grid reddened on `landmark-far`'s service calls. Spelling one flag name
wrong reddened on `home-here` packet 0's flag names. Removing the task outbox from the bucket
lookup reddened on `landmark-here` packet 1, "the pin wrote Task on this Unknown and the
circuit queued it on TeleportLocal". Swapping the tile's two axes reddened on `landmark-far`
packet 1, "the tile, cut from the destination's own handle". Letting the map door ignore its
`IsActive` word reddened on `map-client-inactive`, the pin leaving 0 packets and the circuit
leaving 1. Reading an unreadable body as missing reddened on `landmark-malformed` packet 0,
the first sentence against the second. Answering a zero region handle as found reddened on
`map-zero-handle` the same way, a row at the world origin answering a reply. Quoting the grid
call's scope reddened on `landmark-here`'s service calls. And taking one off the recorded
packet type reddened on `landmark-here` packet 0, `left: 65609` against `right: 65608`.

**What the battery does not carry** is named rather than assumed. It reddens the thirteen
sites its own list names and no others: the 28 recorded cases are not mutated one by one, and
nothing here witnesses a viewer, a grid or a second server. The four throwing rows' stderr
panics are not asserted on, because a spawned task's panic message is not a value the harness
hands back; what is asserted is the silence, the call log and the freed slot. The bucket rule
that gives a queued payload its recorded `categoryName` reads the circuit's own outbox lists
and compares masked wire bytes, so a payload the replay's `queued` did not look at would
answer `Unknown` and redden — which is mutation seven's kill — but a bucket the pin's own
throttle engine had moved between the two lists would not, and the two lists are compared
across the whole recording rather than per packet.

The control the review ran is not one of the thirteen and is not a mutation of the replay at
all: deleting the production zero-handle guard from `ferroan-region` reddened the region's own
test and **not one of the four replay tests**, because the replay supplied a guard of its own
and the two never met. That is the finding the sharing answers — the four reductions now live
in ferroan-client, the region's four sources call them, and the replay feeds them the recorded
answer, so the guard exists once and a row that reddens reddens the code production runs. Re-run
on the shared code the same deletion reddens both: the region's own test answers `Found(0)` where
the pin answers nothing, and the replay's `map-zero-handle` row says "the pin left 0 packet(s)
and the circuit left 1", the reply a `Low(310)` puts on the wire.

**The second control is the destination leg's and is the same shape one leg over.** The review
changed only the production hop's call to send the failure and not the tile, and all five replay
tests passed, including both destination cases, because the replay installs a hop of its own:
a mutation of the region's call reddens nothing there. The one region test that reddened was the
wrong catcher, `an_unknown_region_sends_not_found_and_one_offline_map_block` answering "map block
did not arrive" out of a harness that holds no client and no grid and so never asks
`GridClient::region_by_position` anything. `source_hop.rs`'s tests now read
`fixtures/landmark/round.json` whole and drive `perform`'s real leg over a real grid stub for
each of the two rows whose `GetRegionByPosition` answer is null, `landmark-far` and
`home-destination-gone`, comparing the failure and the tile it emits against that row's own
`sent` and `buffers` bytes with the connection's sequence field masked and nothing else masked,
each row bringing its own agent and session id so the packets compared carry the ids the row
names. Re-run under the suppression the comparison reddens at "the map blocks are not the
recording's" beside that packet test, two region tests red and the region library at 1898 passed
and 2 failed, with all five replay tests still green. What the two waits teach is that a
comparison has to fail at the comparison: waiting for both packets and then comparing lets a
suppressed tile redden a wait first, and an unbounded wait lets the circuit's reliable window
resend the failure into the list being compared, so the wait is for the failure alone and the
tile is given 300 ms, short of `RESEND_AFTER`.

**What no witness here reaches** is the viewer. A landmark teleport that lands in another
region, a map block that arrives and is drawn, a throwing asset service on a grid whose
connector would have caught it: each is a live-grid check, and the recording's own rig
records the first two only as far as the first guard of the cross-region leg.
