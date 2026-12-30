## The asset-transfer worker (P5.117, Q939)

The service half of an asset transfer is `spawn` and `run` in
`crates/ferroan-region/src/asset_transfer_drive.rs` (118 and 129),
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
(160) is `InventoryClient::get_item` and posts `METHOD=GETITEM` with
`ID` and `PRINCIPAL`, the principal being the circuit's agent and
never an id the packet named; `fetch_asset` (183) is
`AssetClient::get_transfer_asset`
(`crates/ferroan-region/src/remote_asset.rs` 134) and asks
`GET /assets/{id}`. What comes back is the two shapes the frame's
gates read: a `TransferItem` carrying `asset_type`, `asset_id`,
`owner_id`, `current_permissions` and the group pair, and a
`TransferAsset` carrying its type code and its body.

The item read has three answers that are all the frame's silence, and
`fetch_item` collapses them into `None` the way the pin's caught
exception does. A refusal the service answers, a row the connector
cannot parse — its `Some(Field::Map(_))` arm does not match, so a
success document with no `<item>` in it is the same null as a row that
is not there — and an unreachable inventory service are one figure
here and three at the pin, where the first is the `false`
`CanGetAgentInventoryItem` answers at 1355, the second a throw out of
the connector and the third an exception `Util.FireAndForget`'s
`catch (Exception e)` (`Util.cs` 3412–3415) logs and drops. The
library fallback at 1349–1352 is not ported: the frame holds one
resolver for an agent's inventory item, and a second one would be a
second answer to the same id.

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
`MAX_ASSET_BODY` (`crates/ferroan-region/src/remote_asset.rs` 42)
bounds what one read may bring back, at 16 MiB, and it is the
region's figure and not the row's:
[`transfer.bytes`](../../../docs/limits/transfer.bytes.md) bounds what
one arrival may be sent and is charged at the answer, before the chunk
loop runs.

The worker is spawned once per region and only when both halves of it
exist. `crates/ferroan-region/src/startup.rs` 2138–2182 takes the
frame's transfer inbox (2151) and builds an asset client and an
inventory client from the two configured URIs, and spawns only when
both come back (2164–2172), because a worker holding one would answer
the other's jobs with a null the viewer reads as "no such asset"; a
missing URI leaves the queue without a worker and the frame logs its
own line (2173–2176), and an inbox already taken is a second warning
(2179–2181). Neither is [`region.transfer-jobs`](../../../docs/limits/region.transfer-jobs.md),
which bounds the queue only while a worker holds it open. Shutdown aborts
the task in `startup.rs`'s two paths (3385–3391 and 3881–3886), and the
[`transfer.inflight`](../../../docs/limits/transfer.inflight.md) figure is
not released here: `release_transfer`
(`crates/ferroan-scene/src/frame/scene_asset_transfer.rs` 705) runs on the
frame thread, from `admit_transfer`'s three refusals (644, 664 and 675) and
from `transfer_fetched` (802), so a worker that dies with a job in flight
leaves the viewer's figure charged until departure, where
`crates/ferroan-scene/src/frame.rs` 15796 removes the tally.

The door in front is this crate's `scene_call.rs`, whose two arms (904
and 914) carry the packet's four fields and the abort's two to
`TerrainFrame::transfer_request` and `transfer_abort`
(`crates/ferroan-scene/src/frame.rs` 8749 and 8771) and return no
reply, as Q735's and Q856's do. The nine tests in
`asset_transfer_drive.rs`'s `mod tests` (191) hold the two reads
against one mock listener carrying both services, every request
recorded so the read the worker ran is observable from outside it: the
item read's body and the four columns the gates read come back, a
refused read is no item, a row with no `<item>` is no item, an
unreachable inventory service is no item, the asset read's type and
body come back, nil asset data is not the null, a missing asset is the
null the -2 answers with, an unreachable asset service is that null,
and `the_worker_runs_the_read_the_job_named` drives `spawn` itself and
reads back `METHOD=GETITEM&ID=…&PRINCIPAL=…` and `/assets/{id}` from
the two services. The frame's gates, the three bounds and the three
answers are [the scene's entry](../../ferroan-scene/entries/asset-transfer-q939.md).
No live-grid or viewer check has run: a real viewer opening a real
notecard is pending.