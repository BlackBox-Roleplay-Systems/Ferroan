## The grid offer delivery (P5.120, Q907)

This clause moved here from `docs/architecture/entries/implemented/018-ferroan-scene.md` in a merge round. That file is ferroan-scene's one row in ARCHITECTURE.md's Implemented table, every item extends it, and a merge that clashes there takes main's row whole (AGENTS.md §8), so the sentence belongs in this crate's own notes and not in the row.

The offer delivery the region's offer worker drives: `TerrainFrame::offer_delivered` takes the bulk update and the offer in one frame request and `Scene::deliver_offer` applies them in that order, which is the only place `InventoryTransferModule` 451's and 461's update ahead of 469's and 504's message is written, and `OfferUpdate`'s two shapes are the two doors `LLClientView.cs` 2855-2859 and 2693-2718 split a node into (Q907).

One post and not two, because the order is the observable: the pin writes the bulk update to the agent's own event queue or feed and then writes the message to the same client, so a viewer is told of the copy before it is offered, and two posts from the region would race over the one channel that holds both.

The region's half — the arm, the worker, the pin's own silent returns and the [`im.grid-offer-jobs`](../../../docs/limits/im.grid-offer-jobs.md) bound — is [the region's entry](../../ferroan-region/entries/grid-arms-q907.md), and what differs from the pin is in [docs/found/Q907.md](../../../docs/found/Q907.md).