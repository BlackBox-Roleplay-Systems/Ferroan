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
is the door that reads a look rather than a presence — the outfit save and the
bot doors — and for those the pin's own source is the appearance the look was
copied from; both halves of that stopped being true on this branch's review
round (Q899 FIX 2 and FIX 3, below), where the two owner doors read the window's
live rows and the presence's own attachment model instead.
`TerrainFrame::presence_look` is the region's door onto that snapshot,
added in Q899's first-pass review so the arrival's own read has a witness: it
answers the look a presence carries — an NPC's seat, else its viewer's link, in
`Scene::presence_look`'s order and without `Scene::root_look`'s `!IsChildAgent`
test — and `TerrainFrame::stored_attachment_rows` answers the presence's live
model beside it, the two being one read's halves and not kept in step. Q899b is
the row that rezzes an NPC's records and keeps the two together;
[docs/found/Q899.md](../../../docs/found/Q899.md) records why the overlay was
rejected, and what the gate that lets it in leaves open.

The two owner doors read the presence and not the snapshot, and they did not
before (Q899 FIX 2). The review's claim was that the copy at `src/bot.rs`'s
`look_appearance` reads the look last seated or carried forward at
`src/frame.rs`'s `save_outfit_look`, and the packet it names is the one the row
above has no name for: the pin dispatches `AgentIsNowWearing` at
`LLClientView.cs` 9379, `AvatarFactoryModule` merges the listed slots into the
presence's own appearance at 1331 and assigns the merged result back at 1344, and
`BotManager.cs` then copies *that object* twice — 513 for a bot create from the
owner and 1610 for the outfit save. Ferroan holds one appearance in three places
and both doors read only the first, so a shirt the viewer replaced came back in
the saved outfit and in every bot cloned from the owner, and a slot the viewer
cleared came back filled. `Scene::owned_appearance` is the read both take now:
`crate::bot::look_appearance` over the look, with the live rows
[`OutfitWindow::get`](../src/outfit_window.rs) holds for the owner laid over its
`outfit.wearables`. The look stays a fallback and not dead code, because the
window is seeded only between an attach and an arrival — the region's
`stored_wearables` door, `circuit_dispatch.rs`'s only caller — so an NPC seat,
which no circuit seeds, and a viewer whose entry `take_or_hold_departed_outfit`
(`frame/scene_state.rs`, [now-wearing.md](now-wearing.md)) took with the presence
answer the look they arrived in, which is the same fallback the circuit's
wearables reply already takes at the pin's null-presence leg
(`AvatarFactoryModule.cs` 1286-1287). `BotManager.cs` 1638's save of a *bot's*
own outfit is deliberately
not changed: 1638 reads `sp.Appearance`, the bot's own presence, and
[`frame/scene_bot_outfits_tags.rs`]'s `save_bot_outfit` already reads that bot's
seat look.

The attachment half is the same read off the second live half, and it landed on
the same round (Q899 FIX 3). `AttachmentsModule`'s wear (1414) and the ground
take-off (859) write the presence's own `AppearanceAttachments` model — the same
object the pin's 1610 copies — and the look never sees those writes again, so a
hat the viewer attached was not attached in the saved outfit and a hat the viewer
took off came back in it. `Scene::owned_appearance` now lays the model's records
over the snapshot's, and one gate stands in front of it. The presence must be a
**viewer**: nothing rezzes or writes an NPC's model until Q899b, so an NPC seat's
model is empty and an unguarded overlay would erase the records its seat look
carries, which is the rejection
[docs/found/Q899.md](../../../docs/found/Q899.md)'s third bullet records and the
half of it FIX 3 answers — the seat keeps the rejection until Q899b gives it
records of its own.

A second gate stood there and the review's round removed it, with the reason it
was load-bearing (Q899 FIX 1). It was `attachments_unread`: on Q571g's leg the
region posted no rows, the model held nothing the arrival did not drain, and the
look held the admitted appearance `login_attachments`
(`crates/ferroan-region/src/avatar.rs`) fell through to — the same `AvatarData`
the pin packs its own presence from at `LLLoginService.cs` 1070–1073 over
`AvatarService.cs` 57–60 — so there the look was the closer of the two and not
the model, and every wear and take-off the session made after that failed read
was thrown away with it, because those write the model and the look never sees
them again. The reason the gate was there was that the model held nothing, so the
fix is to the model and not the gate: `Request::Arrive`'s `None` leg now **seeds**
it from the look's records (`AppearanceAttachments::seed`,
`frame/scene_detach.rs`), as `Scene.cs` 3436 seats the circuit's appearance into
the presence it creates and `ScenePresence.cs` 1239 assigns it. The two answers
then agree on the base, and the model is the wider of them wherever the session
wrote into it. The same review round gave that leg a second source: the empty-URI
leg of `avatar::load` answered `Some(empty)`, a read saying the resident wears
nothing, on a grid that configures no avatar service at all, so the arrival
drained it as an answer, cleared `attachments_unread`, and the next save wrote an
empty row set over the stored rows (`AvatarService.cs` 112 deletes every row the
written appearance does not carry) with nothing left to fall back on. It answers
`None` now, which is the leg the seed reads and the one `login_attachments`
already fell through on. What the flag decides since is the write-back at
[`Scene::queue_save`](../src/frame.rs) and the recording of the wearer's own
changes at [`Scene::note_attachment_change`](../src/frame/attachment_changes.rs),
and nothing else: the attachment model is read whatever it holds.

FIX 2's three cases are `src/frame/tests/outfit_save_q899.rs`, on a hand-built `Scene`
rather than a `TerrainFrame` because both doors and the fold are `Scene` methods,
so the three writes the pin makes across one session happen in one thread with no
queue between them and the store is read back off the scene. Every case also
asserts the look's own snapshot still holds the arrival's shirt, which is what
makes the comparison mean anything: a door that read the look would agree with
the snapshot and disagree with the fold. `a_shirt_the_viewer_replaced_is_the_one_the_outfit_save_stores`
folds a replacement into slot 4 and requires the stored outfit to carry it with
the five unlisted slots untouched;
`a_slot_the_viewer_cleared_stays_cleared_in_the_stored_outfit` folds
`UUID.Zero` into the same slot and requires the stored slot to hold nothing while
slot 0 keeps its row, the pin's own clear (`AvatarWearable.Add` ignores zero,
`AvatarFactoryModule.cs` 1401's comment); and
`a_bot_cloned_from_the_owner_wears_the_shirt_the_viewer_replaced` clones a bot
from the owner after the same fold and reads the seat's look back at `0x21` in
slot 4 and as wide as the seeded row. Reducing `owned_appearance` to the look
alone fails all three with this row's own figures — the two replacement cases
with `[14141414-1414-1414-1414-141414141414]` against `[21212121-2121-2121-2121-212121212121]`
and the clear with the shirt still in it — so none is vacuous.

FIX 3's cases are the same file's other half, on the same hand-built `Scene`
and carrying the same look-snapshot assertion.
`a_hat_the_viewer_attached_is_in_the_stored_outfit` and
`a_hat_the_viewer_took_off_is_gone_from_the_stored_outfit` drive the packet the
circuit posts (112 and 114) over a hat admitted on land its owner holds, and the
stored records are compared field by field against the snapshot's, which differ
on the point, the item and the asset at once: every record the model holds has a
nil asset, because `StoredAttachment` carries none and the scene holds no
inventory rows for `1409`'s `GetItem` to read
([docs/found/Q571c.md](../../../docs/found/Q571c.md)), while the snapshot's carry
one. The take-off case arrives through the region's post rather than a session
wear, so the record it lifts is the one `load` drained and not one the packet
wrote, and `839`'s membership test reads the presence's own list, which the case
seats as `frame/tests/detach.rs`'s scene seats its own.
`an_npc_seat_saves_the_records_its_own_look_carries` clones a bot from an owner
whose model holds a record and then saves the **bot's** outfit — the only cheap
state where `root_look` answers a seat look and no viewer link exists, so the
viewer gate is the whole of what stands between the two.
Removing the overlay fails the first two with the snapshot's record against the
model's and the take-off's stored one record against none; removing the viewer
gate fails the NPC case with `[]`.

The review's own round adds eight cases at the foot of the file and changes one of
these three with them. The case the round deletes,
`a_hat_worn_after_a_failed_login_read_leaves_the_admission_in_the_stored_outfit`,
required the **loss** — the look's admission standing in for the model's wear and
take-off, which was the unread gate's witness — and that is the behaviour the seed
removes, so it is replaced by
`a_hat_worn_after_a_failed_login_read_is_in_the_stored_outfit` and its clone twin,
both of which require the admission and the hat together. The eight are the
review's four causes through both doors: no service and failed read are the `None`
post's two legs, each asserted through `stored_outfit` and through a `create_bot`
clone, and the second pair is the manager's (c) — a read that arrives after the
session has changed the outfit replaces the admitted base with its own rows and
keeps the session's change on top through `AttachmentChanges::reconcile`, on the
adding side and on the removing side. The removing pair answers the hat's **own**
row, so a replay that did not carry the take-off would bring the hat back and the
save would store it. Each case asserts the stored or cloned symptom first and the
explaining legs after it.

The review's FIX adds one case to that file's sixteen and changes two others.
`a_read_that_carried_no_rows_seeds_the_admission_on_both_halves` becomes
`a_read_that_carried_no_rows_honours_the_empty_answer_on_both_halves`: the empty
read was the one leg whose answer the drain did not honour, seeding the admission
the look carried and marking it read, so the save, the model and the clone all
returned the item the service had reported gone.
`a_wear_before_an_empty_read_survives_it_and_the_arrival_does_not` is the same
read with a session change on top, which is the one reading of "reconcile session
changes over the returned base" in which the returned base carries nothing to
reconcile against — the hat survives the clear and the arrival does not.
`a_hat_the_viewer_attached_is_in_the_stored_outfit` moves from a `Drain::Read`
carrying no rows to `Drain::NoService`, because the base it describes — the
admission under the hat — is now laid by the leg that never read rather than by
the leg that read nothing, and the empty read's base is nothing. The rig keeps
the two posts disagreeing on that leg on purpose, and `Drain::look`'s own doc
says why: one region call writes both in production, `circuit_dispatch.rs` 1850
for the look and 1903 for the presence, so they agree on every leg there, while
the review's own first-arrival reproduction "gave the circuit one item at point 6
and posted a successful empty read" — and keeping them apart is what lets a case
say whether the frame's drain or the region's fall-through broke. The region's
half has its own witness in `crates/ferroan-region/src/main.rs`'s
`a_record_with_no_attachment_key_answers_none_of_the_admission`, which walks the
leg through the shipped circuit against a read the pin recorded.

The late-read rig re-arrives through `Request::Arrive` alone and not through
`seat_viewer_root`, whose opening `Request::Pose` would replace the rooted
presence whole — model, unread flag and the recorded stretch alike — and leave the
read answering onto an empty list.
[docs/found/Q899.md](../../../docs/found/Q899.md)'s `Request::Pose` bullet records
that, and the `fresh` gate the same shape cost the seed first. Removing the seed
fails the first four of the eight — the two no-service cases with `[]` and the
two failed-read cases with the hat alone, against the admission and the hat;
removing the reconcile fails the last four with the rows alone — `[shirt]`
against `[shirt, hat]` on the adding side, and the hat's row back against nothing
on the removing side.

The two halves are witnessed beside each other and not asserted here.
`src/appearance_data.rs`'s `pack` and `unpack` are held against
`AvatarAppearance.Pack` (781–869) and `Unpack` (939–1068), the LLSD shape the
column holds being [the stored-row entry](appearance-data-q899.md)'s, and the
layers and attachment records this module carries, enumerated in the order
`src/frame/scene_detach.rs`'s free list answers, are recorded by
[tools/outfit-oracle](../../../tools/outfit-oracle/README.md) and checked by
`cargo xtask outfit verify`, whose four cases
[docs/testing/oracles/outfit.md](../../../docs/testing/oracles/outfit.md) names.