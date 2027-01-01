## The two halves of an outfit an appearance carries

`src/outfit.rs` (Q899, P5.47c1) is the model the pin's wide copy carries and the
four fields a viewer packet reads do not: `AvatarAppearance.m_wearables` and
`m_attachments` (`Source/OpenSim.Framework/AvatarAppearance.cs` 259–275 and
291–294 at Pin10 `7dbaf74dd6`). The copy constructor takes `copyWearables`, and
every door of the pin's that reaches it passes `true` — the bot create from the
owner (`BotManager.cs` 507–514), the two save-appearance doors (1610), the outfit
save (1638) and the create from an outfit (494–505) — so every look a saved
outfit, a cloned bot or a changed outfit produces carries the outfit it was
copied from. The attachment half is copied whatever `copyBaked` is, because 294
sits outside the texture branch.

`Outfit` is the pair and neither half gets a second Rust type beside it:
`wearables` is one `WearableLayers` per wearable type, the avatar service's own
layer type, and `attachments` is one `AttachmentRecord` per record the presence's
model holds. `Outfit::default` is the empty pair, which is what a look built
without an arrival read carries and **not** what `AvatarWearable`'s own default
constructor does — the pin's default appearance fills the six default slots
(`SetDefaultWearables` 327–330) and Ferroan stands in for it with nothing, as
`crate::bot::empty_appearance` already records (docs/found/Q631.md).
`wearable_layers` builds one layer per type through `WearableLayers::add`, the
pin's `AvatarWearable.Add` (`AvatarWearable.cs` 151–165), which is the same method
the wide copy goes through at 268–272, so a nil item is dropped, a repeated item
keeps its first place and takes the last asset, and a layer holds five.
`worn_attachments` builds the attachment half from stored `_ap_` rows through the
presence's own model (`crate::frame::scene_detach::AppearanceAttachments::load`)
rather than a second clear rule beside it, which is Q571e's rule and Q571e1's
walk.

`Outfit::bytes` is the charge the two NPC bounds read: 32 for the two ids of every
worn item and 48 for the three of every attachment record, each id at its own 16,
saturating. The pin reads no cap on either half, so the charge is Ferroan's, and
the two files that name it — `region.npc-appearance-bytes` and
`region.bot-outfit-appearance-bytes` — both carry the same 1 MiB the avatar
service puts on stored appearance rows.

The snapshot and the live value are not the same thing and this module does not
pretend they are. The pin has one dictionary on one appearance; Ferroan has the
presence's model plus the copy the look was built with, so a wear or a take-off
after the arrival moves the model and not the snapshot. What the snapshot is for
is the door that reads a look rather than a presence — the outfit save and the two
bot doors — and for those the pin's own source is the appearance the look was
copied from. `TerrainFrame::presence_look` is the region's door onto that
snapshot, added in Q899's first-pass review so the arrival's own read has a
witness: it answers the look a presence carries — an NPC's seat, else its
viewer's link, in `Scene::presence_look`'s order and without `Scene::root_look`'s
`!IsChildAgent` test — and `TerrainFrame::stored_attachment_rows` answers the
presence's live model beside it, the two being one read's halves and not kept in
step. Q899b is the row that rezzes an NPC's records and keeps the two
together; [docs/found/Q899.md](../../../docs/found/Q899.md) records why the
overlay was rejected.