## The asset-transfer worker (P5.117, Q939)

The service half of an asset transfer is `spawn` and `run` in
`crates/ferroan-region/src/asset_transfer_drive.rs` (130 and 142),
split from the drain loop the way `perform_move` is split from
`move_job` in `inventory_ops_drive.rs` so a test drives the two reads
without a frame, and it runs the two reads the frame thread may not
make. The pin makes both off the packet's own thread already: the
gate's item read is the `GetItem` at `InventoryAccessModule.cs` 1345,
inside the `Util.FireAndForget` the spawn at `LLClientView.cs`
10203–10207 makes under the comment that the permissions check can
block this thread, and `MakeAssetRequest`'s `m_assetService.Get`
(13307) runs on the arrival thread under the comment at 10219 that
"This is non-blocking"; the note at 13306 says only that the bool it
returns is always false. Ferroan's frame thread does no I/O (D6, D39),
so one job is one read and the worker's inbox carries it. `fetch_item`
(179) is `InventoryClient::get_item` and posts `METHOD=GETITEM` with
`ID` and `PRINCIPAL`, the principal being the circuit's agent and
never an id the packet named; `fetch_asset` (222) is
`AssetClient::get_transfer_asset`
(`crates/ferroan-region/src/remote_asset.rs` 172) and asks
`GET /assets/{id}`. What comes back is the two shapes the frame's
gates read: a `TransferItem` carrying `asset_type`, `asset_id`,
`owner_id`, `current_permissions` and the group pair, and a
`TransferAsset` carrying its type code and its body.

The item read has three answers that are all the frame's silence, and
`fetch_item` collapses them into `None`. A refusal the service answers,
a row the connector cannot parse — its `Some(Field::Map(_))` arm does
not match, so a success document with no `<item>` in it is the same
null as a row that is not there — and an unreachable inventory service
are one figure here and **one** at the pin. The first is the `false`
`CanGetAgentInventoryItem` answers at 1355; the other two are nulls out
of `XInventoryServicesConnector.GetItem`
(`OpenSim.Services.Connectors/Inventory/XInventoryServicesConnector.cs`
536–561), which catches every exception its request and its `ReadItem`
raise, logs it at 553 and answers `null` at 554, and which answers
`null` at 546 for a failure document. `InventoryAccessModule.GetItem`
(1422–1431) adds nothing to the three, and the region-side wrapper
`RemoteXInventoryServicesConnector` (307–314) has no catch of its own
to add, so the exception never escapes to `Util.FireAndForget`'s
`catch (Exception e)` (`Util.cs` 3412–3415) on any of them. What the
pin writes beside the second and the third — the `LogError` at 553 —
Ferroan does not, and that is the one difference a viewer cannot see.

The library fallback at 1349–1352 **is** ported, and it is the second
read `fetch_item` runs. The pin searches `ILibraryService`'s
`LibraryRootFolder` for an id the user inventory did not answer, so a
shipped grid's Welcome notecard — the one section of
`NotecardsLibraryItems.xml` 14–22, in the inventory service's
`NotecardsLibrary` archive at Pin10 — opens for a viewer whose own
inventory holds no such row; without the fallback that row is the null
1354–1355 answers and the viewer is told nothing. `fetch_item` asks
`InventoryClient::get_item` first and, on every answer but a row,
`Library::item`, which is the flat index over every row the reader took
and so agrees with `FindItem` on which ids a library holds. The two are
not collapsed into one row shape: the row that answers carries a
`library` flag, because the frame's gate admits a library row on that
flag before it reads any permission (`PermissionsModule.cs` 2096–2102
and 2187–2193, both commented "Implicitly readable") and reads the
masks only for a row that is not one. A miss in both stores is still
`None`, and the fallback runs on an unreachable service too, which is
the pin's own shape and not a generous one: the connector's caught
exception is a null at 554, and 1347 tests for a null rather than for a
success. The pin re-reads the user inventory inside both view gates
(2095 and 2186) and searches the library a second time from there;
Ferroan's one read answers both, so a row that vanished between the two
pin reads would be "Implicitly readable" there and refused here, and no
recorded case or shipped archive turns on it.

The asset read has four and they are three different silences. A
served asset carries its type code and its body. A nil `<Data>` is
**not** the null: the asset exists, so `AssetReceived` reaches
`SendAsset`, whose second refusal at 3734–3738 logs and sends nothing
and the viewer waits. A 404 is the null `AssetReceived` answers with
`SendAssetNotFound` (13339–13350), and a 500 is the transport failure
`MakeGetRequest` collapses into that same null — which is why the
worker returns `None` for both and the frame's one figure covers the
two. A nil id takes that same road and earns that same answer, and the
fetch is the one difference a viewer cannot see: the worker asks the
service for it and the 404 is the null, while the pin never asks at all
— `RegionAssetConnector.Get` (`RegionAssetConnectorModule.cs` 369–373),
the connector all four shipped configs name, short-circuits a zero id
to `callBack(id, sender, null)`, and the oracle scene's
`LocalAssetServicesConnector.Get` (248–249) refuses it without calling
the handler, so no recorded case can stage one. The request is the
worker's and not the viewer's, and
[`transfer.inflight`](../../../docs/limits/transfer.inflight.md)
bounds how many reads one viewer may hold open. The type code travels
because `AssetReceived` tests it at
13364–13366 and refuses a direct `Asset`-source `LSLText` read before
`SendAsset` is reached, which is the whole of `transfer_asset_script`
and the reason the same asset is delivered through source 3.
`MAX_ASSET_BODY` (`crates/ferroan-region/src/remote_asset.rs` 45)
bounds what one read may bring back, at 16 MiB, and it is the
region's figure and not the row's:
[`transfer.bytes`](../../../docs/limits/transfer.bytes.md) bounds the
bytes of transfer answer the viewer's feed still carries, measured at
the answer before the chunk loop runs.

The worker is spawned once per region and only when both halves of it
exist. `crates/ferroan-region/src/startup.rs` 2155–2206 takes the
frame's transfer inbox (2168) and builds an asset client and an
inventory client from the two configured URIs, and spawns only when
both come back (2181–2196), because a worker holding one would answer
the other's jobs with a null the viewer reads as "no such asset"; a
missing URI leaves the queue without a worker and the frame logs its
own line (2197–2200), and an inbox already taken is a second warning
(2203–2205). Neither is [`region.transfer-jobs`](../../../docs/limits/region.transfer-jobs.md),
which bounds the queue only while a worker holds it open. Shutdown aborts
the task in `startup.rs`'s two paths (3422–3428 and 3918–3923), and the
[`transfer.inflight`](../../../docs/limits/transfer.inflight.md) figure is
not released here: `release_transfer`
(`crates/ferroan-scene/src/frame/scene_asset_transfer.rs` 732) runs on the
frame thread, from `admit_transfer`'s three refusals (666, 686 and 697) and
from `transfer_fetched` (837), so a worker that dies with a job in flight
leaves the viewer's figure charged until departure, where
`crates/ferroan-scene/src/frame.rs` 16040 removes the tally. `transfer.bytes`
is not in that tally and is not released here either: it is the feed's own
figure and the feed leaves with the seat.

The door in front is this crate's `scene_call.rs`, whose two arms (934
and 944) carry the packet's four fields and the abort's two to
`TerrainFrame::transfer_request` and `transfer_abort`
(`crates/ferroan-scene/src/frame.rs` 8955 and 8977) and return no
reply, as Q735's and Q856's do. The fourteen tests in
`asset_transfer_drive.rs`'s `mod tests` (230) hold the two reads
against one mock listener carrying both services, every request
recorded so the read the worker ran is observable from outside it: the
item read's body and the four columns the gates read come back, a
refused read is no item, a row with no `<item>` is no item, an
unreachable inventory service is no item, the asset read's type and
body come back, nil asset data is not the null, a missing asset is the
null the -2 answers with, an unreachable asset service is that null,
and `the_worker_runs_the_read_the_job_named` drives `spawn` itself and
reads back `METHOD=GETITEM&ID=…&PRINCIPAL=…` and `/assets/{id}` from
the two services.

Two of the fourteen span the door the other twelve sit behind. They
post a job to a channel the file owns and read the services; none of
them reaches `frame.transfer_fetched(job, fetch)` (158), and all of them
pass with that line disconnected.
`a_running_region_serves_a_recorded_request_with_the_pins_own_answer`
attaches a viewer to a running `TerrainFrame`, posts the recording's own
(153) — decoded off the wire bytes rather than off the fixture's setup
block — through `TerrainFrame::transfer_request`, and reads the (154)
and its three (17)s back off the wearer's feed, comparing every field of
every one against what `TestLLUDPServer` recorded at Pin10 for the same
request: the transfer id, the channel, the target type, the status, the
size, the parameter block's length and its twenty bytes, and per chunk
its number, its status, its length and its bytes. The case is
`transfer_asset_plain`, source `Asset` (2), the one recorded source
`HandleTransferRequest` runs with no permission gate at all (10198), so
the row needs no part staged and no permissions module subscribed; the
mock serves both services and the row asserts the inventory endpoint
was never asked, which is the pin's behaviour on this source. Its
mutation is the callback disconnected, and it reddens that row and the
fourteenth below it while the other twelve stay green — the twelve
passing with the answer never posted is the hole the two rows close.
The fourteenth is the same door on the inventory road:
`a_running_region_serves_a_recorded_inventory_item_with_the_pins_own_answer`
replays the successful inventory request at
`fixtures/xfer/observations.json` 4328, the case `transfer_agent_item`,
through the same running region and asserts the item read and the asset
read behind it in that order, so a viewer opening an inventory item is
seen to receive its contents. Discard the answer of every item job before
`frame.transfer_fetched` and that row fails alone.

Three of the fourteen hold the two stores against each other, on the tree
`library_with_the_cards` writes from the pin's own two library files:
`the_pins_welcome_notecard_row_answers_the_inventory_miss` answers an
inventory null with the Welcome notecard's row and the permissions its
reader defaults leave in place, `an_inventory_hit_is_not_a_library_row`
holds a row in both stores under one id and proves 1345 answered first
by the asset id the inventory serves rather than the library's, and
`an_id_neither_store_holds_is_no_item` is 1354–1355 with a library that
is loaded and holds two rows. The helper's own assertion is part of the
evidence: it reads both sections back, which is what distinct section
names buy, since a repeated name keeps the first section
(`crates/ferroan-services/src/library.rs` 950–953).

The frame's gates, the three bounds and the three
answers are [the scene's entry](../../ferroan-scene/entries/asset-transfer-q939.md).
No live-grid or viewer check has run: a real viewer opening a real
notecard is pending.