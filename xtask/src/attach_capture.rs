// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The attach scenario's two recordings, compared by packet type.
//!
//! A C# run writes `attach/attach.json` under the run directory. A Ferroan run
//! builds the same document from its own capture and requires
//! [`compared`] of it to equal [`compared`] of `fixtures/attach/attach.json`,
//! naming the first line that differs and leaving its own document — the window
//! as it held it, repeats and all — beside the error.
//!
//! What is in it:
//!
//! * `sent` — every inbound packet of the six the module dispatches
//!   (`LLClientView.cs` 9382–9448), which the scenario sends once each in the
//!   order `tools/bot/src/scenario/attach.rs` drives them, in capture order.
//! * `received` — one list per outbound packet type, each in capture order:
//!   full and terse `ObjectUpdate`, `KillObject`, `AgentAlertMessage`,
//!   `ClearFollowCamProperties`, `UpdateCreateInventoryItem` and
//!   `RemoveInventoryItem`. Grouping by type rather than keeping one flat list
//!   is deliberate: the pin schedules a `267` against a `16` inside one step at
//!   a few milliseconds' difference, and two runs of this scenario at the same
//!   pin put the same two packets 15 ms apart in opposite orders. Where two
//!   types interleave is therefore not a fact about either server; the order
//!   inside one type is. An entry of the `12` group is **one object block**, not
//!   one datagram, and carries the object it belongs to; every other group holds
//!   one entry per datagram and names no object. See **The division over the
//!   messages is not compared** below.
//!
//! The window opens at the first inbound attachment packet, so the arrival's
//! initial object data is not in it, and closes at the first `DeRezObject`
//! (291) behind the six, which is the scenario putting its objects away. What
//! follows that is cleanup rather than the module's business, and it is also
//! where the capture's tail — the part that depends on how long the run waits
//! before it logs out — would otherwise reach the comparison.
//!
//! Every entry carries `type` (the template number), `flags` (the reliable
//! bit), `len` (the masked body's length, after zero-decoding) and either
//! `body` as hex or `sha256`. An `ObjectUpdate` (12) entry also carries
//! `object`, the local id of the block's object, and its `len` is the length of
//! the single-block message that block is re-encoded into rather than of the
//! datagram it arrived in.
//!
//! What is left out, and why:
//!
//! * **Times.** A capture's `time_ms` is when the proxy saw the datagram.
//! * **Sequence numbers, acks and the zerocode bit.** The first two are per
//!   circuit, and flow control rather than content. The zerocode bit is
//!   framing: a body is zero-decoded before either server's is read, so one
//!   body arrives under either bit, and the two servers set it differently on
//!   purpose. The pin zerocodes `ImprovedTerseObjectUpdate` (15) against its
//!   own template (`LLClientView.cs` 4968–4973, "zero code is not as spec")
//!   and `RemoveInventoryItem` (270) (`LLClientView.cs` 2920), where Ferroan
//!   takes the bit from the template (`docs/PROTOCOL.md`). Those two are
//!   the only packets this document publishes where the servers differ, and
//!   the difference is framing rather than content. The **reliable** bit is
//!   published, because a packet the pin sends reliably and Ferroan sends
//!   unreliably is a real difference.
//! * **Ids.** Item, object, transaction, folder, asset, sound and session ids
//!   are drawn per run, and a rez from inventory builds a fresh group under a
//!   fresh random uuid (`AttachmentsModule.cs` 1303, where
//!   `RezSingleAttachmentFromInventoryInternal` calls `RezObject`). Each becomes
//!   a token, so a body keeps the relations between ids without keeping any one
//!   number. Local ids do the same.
//! * **The order an object is named in.** An object's own two tokens are handed
//!   out before the window is walked, by [`Walk::name`]: the pass announces every
//!   id the window names — the `sent` list's and the received types that name no
//!   object's, in arrival order — then surveys the object blocks, takes every
//!   object that announcement or an earlier entry has not named yet, digests each
//!   one's blocks with every run-specific value masked and every exact repeat of
//!   one out, sorts the objects by those digests and gives them their tokens in
//!   that order. A name therefore does not depend on which object a batcher
//!   happened to put first. Allocated at first sight it did, and two objects
//!   neither the `sent` list nor an earlier entry had named were published under
//!   exchanged names when their arrival was reversed — the review's case, held by
//!   `two_objects_the_window_has_not_named_are_ordered_by_content_not_arrival`
//!   below. Two objects whose masked digests are equal are ordered by their whole
//!   sequences, and two whose sequences are equal too cannot be told apart and
//!   keep the order they arrived in.
//!
//!   The announcement runs first and the digest reads a complete map, because a
//!   digest of a block that names an id a *later* packet announces carried that
//!   id raw and the raw bytes are drawn per run: the review's first finding, held
//!   by `an_item_a_later_request_names_does_not_move_an_objects_name` below. And
//!   the repeats come out before the sort, because the comparison lowers them out
//!   of the document afterwards and a name must not depend on a block the document
//!   does not carry: the review's second finding, held by
//!   `an_exact_repeat_does_not_reverse_the_names_two_objects_are_given` below.
//!   [`Repeats`] is that rule written once and asked in both places, and its
//!   fingerprint for the ranking is [`RepeatKey`]: the block's normalised bytes
//!   beside the parent, the owner and the sound it names, because the entry the
//!   comparison fingerprints carries all three as tokens while those bytes
//!   collapse each of them. The review's second finding named the parent; the
//!   sound and the owner were measured on this branch to behave the same way, held
//!   by `a_changed_sound_and_a_changed_owner_are_not_exact_repeats_either` below.
//! * **`RegionHandle` and time dilation.** The handle is drawn per region boot
//!   and the dilation is the physics window's ratio, which drops below 1
//!   whenever a heartbeat runs late.
//! * **`CreationDate`.** A wall clock, in `UpdateCreateInventoryItem`.
//! * **The two CRCs.** An `ObjectUpdate` block's CRC is the part's
//!   `PseudoCRC`, seeded from `DateTime.UtcNow.Ticks` and incremented on every
//!   mutation (`SceneObjectPart.cs` 463; written into the block at
//!   `LLClientView.cs` 7717). A `267` block's CRC is a checksum of the ids in
//!   that same block (`LLClientView.cs` 2908–2915). Neither carries anything
//!   the ids and the clock do not.
//! * **Avatar blocks.** An avatar's own `ObjectUpdate` block and terse block
//!   carry its position and velocity, which follow each side's frame timing.
//!   `PCode.Avatar` is read once, by [`Walk::avatar_locals`], which registers
//!   every local id that ever carried it in the whole capture. The window then
//!   drops a block by that id alone, full and terse alike, and a packet left
//!   without a block goes with them.
//!
//! A decoded `omitted_trailing_blocks` is neither published nor masked: the
//! generated `encode_body` reads it only to drop the trailing count byte of an
//! *empty* block list (`crates/ferroan-protocol/build.rs`), and a packet left
//! without a block goes before it reaches that.
//!
//! Everything else is compared byte for byte. Every datagram is re-encoded from
//! its decoded message before it is published — a `12` once per object block it
//! carries, each block alone under the same masked region data — so one that does
//! not re-encode is refused rather than compared, and retransmissions are
//! skipped as each circuit's own. A body of at most [`LITERAL`] masked bytes is
//! published as its hex and a larger one as its SHA-256, which keeps the fixture
//! a digest plus representative literal cases rather than a dump.
//!
//! **The division over the messages is not compared.** A full `ObjectUpdate`
//! datagram holds as many object blocks as its batcher let it carry, and how
//! many that is follows from the sender's frame and from how many objects
//! happened to change together. The pin rezzes both attachments inside one
//! handler call and its batcher puts both blocks in one 691-byte datagram; this
//! side rezzes one attachment per job ([D6](docs/DECISIONS.md)) and the same two
//! blocks arrive as two 351-byte datagrams. Neither division is a fact about the
//! object and no viewer depends on either, because the client applies each block
//! as it arrives; the pin's own division is not the same in every run, and both
//! sides' batchers split at the same 900 zero-coded bytes
//! (`LLClientView.cs` 5342–5431). So a `12` is published one entry per object
//! block, each named by the object it belongs to, and the comparison reads
//! objects rather than messages: the number of messages and their lengths are
//! not compared, and an object that is missing, doubled beyond the repeats below,
//! or different stays red. The division is a known difference between the two
//! servers, named here rather than fixed on either side.
//!
//! **Nor is the order across objects.** The same batcher rule puts two objects'
//! blocks in whichever datagram had room, so which of two objects' entries comes
//! first in the stream is a fact about the run and not about either server; the
//! review of this row swapped the adjacent blocks of two objects in the
//! committed fixture and the comparison went red on a run that had sent every
//! byte of both. [`compared`] therefore regroups each received list by the
//! object it names ([`object_order`]) and compares each object's own sequence in
//! the order the run sent it. What stays red is a block that is missing, doubled
//! beyond the repeats below, different in a byte, or out of order *within* its
//! object.
//!
//! `ObjectUpdateCompressed` (13) is taken apart the same way. `message_template.msg`
//! gives its blocks as `{UpdateFlags U32}{Data Variable 2}` and so names no field
//! of their own, but the pin writes the object into the data block it carries:
//! `CreateCompressedUpdateBlockZC` adds the part uuid and then the local id ahead
//! of every other field, in the trees-and-grass branch at `LLClientView.cs`
//! 8167–8168 and in the general branch at 8329–8330, at Pin10 `7dbaf74dd6`. So a
//! compressed block names its object exactly as a full one does, is published one
//! entry per block under the same masked region data, and joins the per-object
//! comparison above. None of the runs measured produced one, which is why the
//! reader below is checked against a synthetic run and not against a capture.
//!
//! **The comparison leaves exact repeats out, and only of two types.** The
//! published document carries every entry the window held, and the fixture is
//! what one C# run at the pin wrote from it. The pin does not hold still about
//! the two types named here and about nothing else.
//! `SceneObjectGroup.cs` 3043–3046 sends a kill at once *and* enqueues a delayed
//! one, so the fixture's own `16` group carries two kills of each object and one
//! run carried three of one; and three runs brought a `12` block back
//! byte-identical 91 ms later under a different sequence number, which is not a
//! circuit retransmission but the batcher's drain running a second time over
//! blocks it had already sent. [`compared`] therefore drops an entry of those two
//! types that is identical to an earlier entry of the same group of the same
//! run, on both sides, and compares what is left. The other six received types
//! are one per action, never differed across the runs measured, and are read with
//! their multiplicity: a repeat of a `267` or a `270` is a difference and is
//! reported as one. `13` is one of the six and no measured run produced one, so
//! its multiplicity is a claim this rule has not measured rather than one it has;
//! the strict reading is the one that cannot hide a difference, and it is the one
//! taken until a run produces one to measure.
//!
//! **What the three passes together measure.** Every run directory this machine
//! holds was re-derived from its own `capture-udp.cap` and compared with the
//! committed fixture under the rule as it stands. There are 22. Two the
//! comparison cannot read: `20480-2170292` holds nothing but a state lock, its
//! run having been stopped before the grid came up, and `20480-1185697` has a
//! capture that reads and a window it cannot yield, that run having sent three of
//! the module's six packets. Of the **20** left, **17 are green and 3 red**.
//! Both runs made on this row's merged tip are among the green — the C# one
//! `20480-4144110` and the Ferroan one `20480-4173289` — and so is the fixture's
//! own run `20480-3621763`, whose capture the fixture was re-derived from.
//! `31200-2534353` is a twenty-second directory the fixture's own README did not
//! count, and is green.
//!
//! The three red are all older than the fixture and than this row's fixes, and
//! [docs/found/Q571g.md](../../docs/found/Q571g.md) carries each. One is an
//! earlier shape of the scenario, `20480-1240791` of 26 December, whose own walk
//! reported three worn attachments where the current one reports one: its capture
//! holds 23 received entries against the fixture's 18, six objects and five kills
//! against three and four, and it parts at line 19, which is in the **sent** list
//! and not in a received group at all. The other two are Ferroan runs of 26 and
//! 27 December, and what is left of them is a **token rank** and not a masking
//! gap: each differs from the fixture in single bytes, and every one of those
//! bytes is the last hex digit of a uuid written in token form. In `20480-1773094`
//! it is one byte at offset 273 of object 470614018's last `12` block, the
//! `AttachItemID STRING RW SV <uuid>` name value's, which the fixture hands rank
//! `…0a` and the run hands `…09`. In `28800-2995583` it is one byte at offset 31
//! of each of that object's three `12` blocks and the same rank again in a `160`
//! and a `267`: the object's own uuid, rank `…09` in the fixture and `…08` in the
//! run. A rank follows from how many ids the two servers announce before the one
//! in question, and [`Walk::name`] orders the objects among themselves and
//! nothing else, so this is the class of difference the naming pass does not
//! reach. Neither run nor the fixture publishes a raw uuid: the naming pass
//! registers every id the window announces before it publishes a body, which is
//! what turned the third of the three, `25600-3838973`, green.
//!
//! **The naming pass is what makes the fixture reproducible at all.** Re-derived
//! with [`Walk::name`] turned off and nothing else changed, the split is **0 green
//! and 20 red**, every one of the 20 parting at line 47 — the fixture's first
//! `12` entry, object 470614016's — because the names in that body are the ones
//! the pass handed out. The two rules below are not why any red stands:
//! [`object_order`] moves entries between objects and nothing else, so it cannot
//! reach a difference in the sent list, which [`compared`] carries through
//! untouched. What the per-object sort buys is the removal of a class of red the
//! set never happened to contain: the review of this row swapped the adjacent
//! blocks of two objects in the committed fixture, every block keeping its bytes
//! and each object keeping its own sequence, and the comparison went red on a run
//! that had sent every byte of both.
//!
//! **The rule's own limit is the kill count.** Lowering the fixture's two
//! identical kills of one object to one means the comparison does not witness how
//! many kills a region sends, and a run sending a single kill per object would
//! compare green. The published entry carries no time, so the 91 ms re-sends
//! cannot be keyed apart from the designed pair, and the pin's own runs falsify
//! a fixed count in either group, which is why the rule exempts them at all. This
//! side's delete sends the pin's pair, so what the rule hides is a regression on
//! this side and not a difference between the servers.
//!
//! `ObjectUpdateCached` (14) is refused rather than skipped, because it carries
//! no block layout this comparator decodes — `{ID U32}{CRC U32}{UpdateFlags
//! U32}`, so there is no block to name an object by — and a run that produced one
//! is not a run this comparison read. That is a guard on the run and not a
//! description of a setting: the pin defaults `SupportViewerObjectsCache` to true
//! (`LLUDPServer.cs` 361, read from `[ClientStack.LindenUDP]` at 424), and
//! `region_server_ini` in `xtask/src/grid.rs` writes a key only for a stored
//! scene or a prim capture, which `attach` is neither — its home store is
//! `Standard` — so the run carries the pin's default. None of the 20 runs the
//! comparison read produced one, so the guard has never fired.
//!
//! The capture is read whole through `records`, which bounds it at
//! `MAX_CAPTURE` (64 MiB) and takes its complete prefix; no field of a decoded
//! message is indexed without a length check first. The two id maps and the
//! avatar set are keyed by what a datagram carries rather than by its bytes, so
//! they carry a bound of their own, [`MAX_TOKENS`] (limit `live.attach-tokens`),
//! checked once per datagram before it is decoded in all three passes over the
//! file — the avatar walk, and the two that read the window, [`Walk::name`] and
//! the walk that publishes it. The naming pass cannot be bounded by the maps
//! alone, because it sorts the objects it has surveyed by the digest of their
//! masked blocks and hands out their names only after the sort, so it holds ids
//! the maps do not carry yet; its own count is therefore added to the maps' and
//! the two are refused and reported together, the refusal naming the registered
//! count, the held count and the two together. That held count over-counts an id
//! the maps already hold, by one for each reference a block makes to a parent, a
//! sound or an owner it has not been given yet.
//!
//! **The naming pass registers what the window announces, and that is a masking
//! gain.** [`Walk::announce`] calls `sent` and `received` over the whole window
//! before it publishes anything and before it digests anything, so every id the
//! window announces is in the maps before the first body is written and before
//! the first digest reads them, and a body that names an id no structured field
//! of its own announced publishes a token where it published the raw id. Three
//! older Ferroan runs carried such an id at the `112` step's `AttachItemID`, a
//! raw inventory-item uuid; all three publish a token now, and one of them,
//! `25600-3838973`, is green as a result.
//!
//! The mask goes one step further than the ids the window announces and covers an
//! id it announces *nowhere*. [`mask_unnamed_uuids`] replaces every uuid written
//! into a name value's text with [`UNNAMED_UUID`] when no packet has named it, and
//! `AttachItemID` — the one key a worn group's root carries, at
//! `crates/ferroan-scene/src/prim_update.rs` 288 — is written that way. A binary
//! blob is not searched: a uuid in one has no delimiter to read, and it is named
//! by the field that carries it or it never reaches the digest. A compressed
//! block carries no name value at all
//! (`crates/ferroan-scene/src/compressed_update.rs` 41). **Both passes run it**,
//! the ranking over the block it digests and the publishing walk over the block it
//! re-encodes, because the review's first finding of 29 December was the two
//! disagreeing about exactly this field: the pin writes the inventory item uuid
//! into the name value as text at `LLClientView.cs` 7687, so an item the window
//! names nowhere is a uuid drawn per run and a body carrying it raw is a body no
//! second run shares. An id the window *has* named keeps its token in both passes,
//! which is what keeps a real reassignment visible. The cost is that two items
//! neither server's packets name are one value as far as the comparison is
//! concerned, so a difference between them is outside what it can see — the same
//! class of limit the wholesale exchange below records.
//!
//! **One unnamed uuid is not one fact, and the mask carries two values.** The pin
//! writes the group's *own* part uuid into `AttachItemID` when `FromItemID` is
//! zero and the inventory item's otherwise (`LLClientView.cs` 7685 and 7687), and
//! both arrive at the mask unnamed: the naming pass registers an object's own uuid
//! only after it has sorted, and an item no packet names is unnamed by
//! construction. A single value collapses the two, so two roots that differ only
//! in which form they carry tie on their whole digest, take their tokens in
//! arrival order at the stable sort, and then publish differently — publication
//! consults the expanded map, where the first root's own uuid *is* registered, so
//! it leaves as that token and the second leaves as [`UNNAMED_UUID`] — and
//! reversing the two blocks in one datagram moves the document. A name value that
//! carries the block's own uuid therefore leaves as [`SELF_UUID`] in the ranking
//! and as its own token in the body, and [`UNNAMED_UUID`] stays the value for an
//! item nothing names. The ranking's two forms are distinguishable and the body's
//! were already; see [`SELF_UUID`].
//!
//! **The pass's own limit is a wholesale exchange of content.** Two objects
//! nothing else in the window has named are ordered by the digest of their
//! masked blocks, and the digest masks out the very bytes — each one's uuid and
//! local id — that would tell them apart. Give each object the other's content
//! and the digests trade places, the sort trades the two objects' names with
//! them, and the document that comes out is the one the unexchanged run wrote:
//! measured over both divisions and both the pinned and unpinned construction,
//! an unpinned exchange is invisible and a pinned one — where a `16` ahead of the
//! `12` has named both objects, so their tokens are fixed before any block is
//! read — is red. The comparison therefore sees a difference of content between
//! two objects only where something has named them first, and a wholesale swap
//! between two objects nothing has named is outside what it can see. That is a
//! property of the masking and not of the ordering: a name reproducible across a
//! C# recording and a Ferroan recording, whose ids are drawn per run, cannot be
//! derived from an id, and the id is the only byte an exchange moves.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use ferroan_capture::{Kind, Record};
use ferroan_protocol::msgs::{
    AgentAlertMessage, ClearFollowCamProperties, DeRezObject, DetachAttachmentIntoInv,
    ImprovedTerseObjectUpdate, KillObject, ObjectAttach, ObjectDetach, ObjectDrop, ObjectUpdate,
    ObjectUpdateCached, ObjectUpdateCompressed, RemoveInventoryItem, RezMultipleAttachmentsFromInv,
    RezSingleAttachmentFromInv, UpdateCreateInventoryItem, object_update, object_update_compressed,
};
use ferroan_protocol::{IncomingPacket, Msg, MsgId, PacketFlags, Writer, parse_packet};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::login_capture::{object_cross::decode_original, records};

const FILE: &str = "attach.json";
/// A masked body at or below this many bytes is published as its hex; a larger
/// one as its SHA-256.
const LITERAL: usize = 64;
/// The harness account in published bodies.
const ACCOUNT: Uuid = Uuid::from_u128(100);
/// Item, object, transaction, folder, asset, sound and session ids become this
/// plus their order of first appearance.
const UUID_BASE: u128 = 0xa771_0000_0000_0000_0000_0000_0000_0000;
/// Local ids become this plus their order of first appearance.
const LOCAL_BASE: u32 = 0x1c0d_0000;
/// `PCode.Avatar`.
const PCODE_AVATAR: u8 = 47;
/// The one header bit this comparison publishes: whether the datagram is
/// reliable. The zerocode bit is framing, not content, and the two servers
/// disagree about it by design — see the module doc.
const PUBLISHED: u8 = PacketFlags::RELIABLE;
/// Where a terse block's local id sits: the first four bytes, little endian
/// (`crates/ferroan-scene/src/terse.rs`'s `avatar_block` and `prim_block`).
const LOCAL_AT: usize = 4;
/// Where an `ObjectUpdateCompressed` block's part uuid sits: the first sixteen
/// bytes of its data. The pin writes it ahead of every other field in both of
/// its `CreateCompressedUpdateBlockZC` branches — trees and grass at
/// `LLClientView.cs` 8167 and the general branch at 8329, at Pin10
/// `7dbaf74dd6` — so a compressed block names its object as a full one does.
const COMPRESSED_UUID_AT: usize = 0;
/// Where that block's local id sits: the u32 the pin writes second, at 8168 and
/// 8330, little endian.
const COMPRESSED_LOCAL_AT: usize = 16;
/// Where that block's `PseudoCRC` sits: a u32 after the pcode and state bytes
/// the pin writes between the local id and the CRC (8169–8171, 8331–8333). It
/// is seeded from `DateTime.UtcNow.Ticks` and incremented on every mutation
/// (`SceneObjectPart.cs` 463, 3248), so it leaves with the ids as a full
/// block's `crc` does.
const COMPRESSED_CRC_AT: usize = 22;
/// The fewest bytes a compressed block's data can hold and still carry every
/// field above. A block shorter than this is not one this comparator reads.
const COMPRESSED_HEAD: usize = COMPRESSED_CRC_AT + 4;
/// Where that block's `CompressedFlags` sit: the u32 the pin writes after the
/// rotation, at `LLClientView.cs` 8342, at Pin10 `7dbaf74dd6`. Measured on the
/// captured blocks the comparator's own tests read — `part-2.bin` carries `0x20`
/// there, `part-9.bin` `0xa0` and the tree at `part-3.bin` `0x02` — and the
/// offset `xtask/src/prim_compressed.rs` reads for the same purpose.
const COMPRESSED_FLAGS_AT: usize = 64;
/// `CompressedFlags.HasParent` (`LLClientView.cs` 7878). The pin sets it from the
/// same `part.ParentID != 0` test that writes the field (8262–8266 and
/// 8353–8355), so flag and field are in lockstep and the flag alone says whether
/// the four bytes are there.
const COMPRESSED_HAS_PARENT: u32 = 0x20;
/// `CompressedFlags.HasAngularVelocity` (7882). The pin writes twelve bytes of
/// angular velocity between the owner and the parent when it is set (8349–8351),
/// so it moves the parent twelve bytes later.
const COMPRESSED_HAS_ANGULAR_VELOCITY: u32 = 0x80;
/// Where the parent sits with no angular velocity ahead of it: the four bytes
/// after the owner's sixteen, which follow the flags. The pin writes the parent
/// part's own local id here, at 8355.
const COMPRESSED_PARENT_AT: usize = COMPRESSED_FLAGS_AT + 4 + 16;
/// What [`COMPRESSED_HAS_ANGULAR_VELOCITY`] moves it by: the vector the pin
/// writes at 8351.
const COMPRESSED_ANGULAR_VELOCITY: usize = 12;
/// The packet the scenario sends to put its objects away. The first one behind
/// the module's six closes the window: what follows is cleanup, not the module.
const CLEANUP: MsgId = DeRezObject::ID;
/// How many distinct ids [`Tokens`] may register in all three of its maps
/// together (limit `live.attach-tokens`). The capture is already bounded at
/// `capture.file-bytes`, but that bound is on bytes and these maps are keyed by
/// the ids a datagram carries, so without this they grow with the smallest
/// datagram the format allows rather than with anything a run produces. The
/// recording's window registers a handful; a live run's whole capture registers
/// tens. The check runs once per datagram, before it is decoded, so the maps
/// reach this bound and no more than one datagram's own ids past it.
const MAX_TOKENS: usize = 100_000;

/// The module's six client packets, in the order the scenario sends them.
const SENT: [MsgId; 6] = [
    RezSingleAttachmentFromInv::ID,
    ObjectDetach::ID,
    RezMultipleAttachmentsFromInv::ID,
    DetachAttachmentIntoInv::ID,
    ObjectDrop::ID,
    ObjectAttach::ID,
];

/// What an attachment path sends back, and what this comparison reads of it.
const RECEIVED: [MsgId; 8] = [
    ObjectUpdate::ID,
    ObjectUpdateCompressed::ID,
    ImprovedTerseObjectUpdate::ID,
    KillObject::ID,
    AgentAlertMessage::ID,
    ClearFollowCamProperties::ID,
    UpdateCreateInventoryItem::ID,
    RemoveInventoryItem::ID,
];

/// The one whose blocks this comparator does not decode, so a run that produced
/// one is refused rather than compared without it. `ObjectUpdateCached` (14) is
/// `{ID U32}{CRC U32}{UpdateFlags U32}` and carries no block to name an object
/// by. See the module doc: the pin defaults the viewer object cache on and this
/// row's region writes no key to turn it off, so a run can produce one.
const FORBIDDEN: [MsgId; 1] = [ObjectUpdateCached::ID];

pub(super) fn extract(root: &Path, ferroan: bool) -> Result<String, String> {
    let udp = records(&root.join("capture-udp.cap"))?;
    let (document, line) = select(&udp)?;
    let text = print(&document)?;
    if ferroan {
        let path = fixture_dir().join(FILE);
        let stored = fs::read_to_string(&path)
            .map_err(|error| format!("could not read {}: {error}", path.display()))?;
        let fixture: Value = serde_json::from_str(&stored)
            .map_err(|error| format!("could not read {} as a document: {error}", path.display()))?;
        let want = print(&compared(&fixture)?)?;
        let got = print(&compared(&document)?)?;
        if want != got {
            let mine = root.join("attach-ferroan.json");
            fs::write(&mine, &text).map_err(|error| error.to_string())?;
            return Err(format!(
                "attach: the Ferroan capture differs from the C# fixture, with the pin's own repeats of the {} left out of both, {}; this run's document as the window held it is {}",
                repeatable_names(),
                first_difference(&want, &got),
                mine.display()
            ));
        }
        return Ok(format!(
            "attach: {line}, matching the C# fixture with ids, times, the sequence and the ack bits, the region handle, the time dilation, the creation date, the two CRCs and the avatar's own blocks masked, and with the exact repeats of the {} left out of both sides",
            repeatable_names()
        ));
    }
    let dir = root.join("attach");
    fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    fs::write(dir.join(FILE), &text).map_err(|error| error.to_string())?;
    Ok(format!("attach: fixture in {}, {line}", dir.display()))
}

/// A document as text, the fixture's own form: pretty, one trailing newline.
fn print(value: &Value) -> Result<String, String> {
    let mut text = serde_json::to_string_pretty(value).map_err(|error| error.to_string())?;
    text.push('\n');
    Ok(text)
}

/// The two received types the comparison reads without exact repeats, named the
/// way the document names them.
fn repeatable_names() -> String {
    let mut names: Vec<String> = [ObjectUpdate::ID, KillObject::ID]
        .iter()
        .map(|id| number(*id).to_string())
        .collect();
    names.sort();
    names.join(" and ")
}

/// Is this received type one the pin does not hold still about repeating itself?
/// A key that is not a number is not one, so an unreadable document is compared
/// in full rather than partly exempted.
fn repeatable(name: &str) -> bool {
    let Ok(parsed) = name.parse::<u32>() else {
        return false;
    };
    parsed == number(ObjectUpdate::ID) || parsed == number(KillObject::ID)
}

/// The exact-repeat rule, in the one place it is written.
///
/// A fingerprint that has been seen before is a repeat and does not keep its
/// place; the first of its kind does. The comparison asks it of a published
/// entry, keyed by the canonical text of the entry, within one group of one run.
/// The ranking asks it of an object block, keyed by the block's whole
/// normalised bytes beside the parent, the owner and the sound it names
/// ([`RepeatKey`]), within one object's sequence — the same rule over the two
/// forms of one normalisation, which is what keeps the two from drifting apart.
///
/// They agree only while the ranking's fingerprint carries everything the
/// comparison's entry is made of. A type `12` entry is its object's token, its
/// flags, its length and its published bytes; the object's token is constant
/// within one object's sequence, but the published bytes carry the parent, the
/// owner and the sound as *tokens* while [`masked_block`] collapses each of the
/// three to zero or to nil when the window has not named it. Two blocks of one
/// object with equal normalised bytes therefore do not always publish equal
/// entries, and a fingerprint of the bytes alone reads a change to any of the
/// three as an exact repeat. [`RepeatKey`] is those bytes plus those three ids,
/// which is the comparison's normalised stream in the form the survey holds.
///
/// The review's second finding was the rule asked in one place and not the
/// other — the comparison lowered a repeat out of the document while the sequence
/// the names were sorted by still carried it, so sending one object's initial
/// block a second time reversed the names of two objects tied on it. The parent
/// is the field that finding named; the sound and the owner collapse in the same
/// way and were measured the same way on this branch.
///
/// The fingerprint is generic because the two readers hold different forms of the
/// same thing, and each is keyed by its own so neither has to hash a form to
/// compare it: a collision in the ranking's key would drop a block the ranking
/// should keep, and a collision in the comparison's would drop an entry it should
/// not, so both keys are the whole form and not a digest of one.
struct Repeats<F> {
    seen: BTreeSet<F>,
}

impl<F> Default for Repeats<F> {
    fn default() -> Self {
        Self {
            seen: BTreeSet::new(),
        }
    }
}

impl<F: Ord> Repeats<F> {
    fn new() -> Self {
        Self::default()
    }

    /// Does this fingerprint keep its place, or is it a repeat of one before it?
    fn keeps(&mut self, fingerprint: F) -> bool {
        self.seen.insert(fingerprint)
    }
}

/// The ranking's exact-repeat fingerprint: one block's normalised bytes beside
/// the three ids the comparison's entry carries as tokens and those bytes
/// collapse.
///
/// [`masked_block`] zeroes the parent and gives an owner and a sound the window
/// has not named nil, so the bytes alone cannot tell two blocks of one object
/// apart when they differ in any of the three, while the entry each publishes
/// carries all three as tokens — `LLClientView.cs` 7731 writes the parent part's
/// local id into the block, and [`Walk::object_update_blocks`] maps the parent,
/// the owner through [`Walk::alias`] and the sound. A key of the bytes alone
/// reads a cleared parent, a changed sound or a changed owner as an exact repeat
/// of the block before it and lowers it out of the sequence the names are sorted
/// by, while the document keeps the entry.
///
/// The ids are in the key and not in the bytes, and they reach no digest and no
/// body: they decide only whether this block keeps a place in the sequence.
/// [`Tokens::local`] and [`Tokens::uuid`] are injective — a distinct id is handed
/// a distinct token, and `0` and nil stay what they are — so the id a block names
/// and the token its entry carries answer "the same parent, owner or sound as an
/// earlier block of this object" alike, and the key holds the form the survey has
/// rather than the form the document has.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct RepeatKey {
    /// The block's normalised bytes, the whole form and not a digest of it, for
    /// the reason [`Repeats`] gives.
    bytes: Vec<u8>,
    /// The parent local id the block names.
    parent: u32,
    /// The owner uuid the block names.
    owner: Uuid,
    /// The sound uuid the block names.
    sound: Uuid,
}

/// The document as the comparison reads it: `sent` untouched, and `received`
/// with an entry of a [`repeatable`] type dropped when an earlier entry of the
/// same group of the same run is identical to it, and with every group's entries
/// then [ordered by the object](object_order) they name.
///
/// `counts` is not part of what comes back. It is a readout of the traffic the
/// run carried, this side's own document carries it unlowered beside the error,
/// and a count the comparison had taken down would read as one the region sent.
fn compared(document: &Value) -> Result<Value, String> {
    let sent = document
        .get("sent")
        .ok_or("a document carries no sent list")?
        .clone();
    let received = document
        .get("received")
        .and_then(Value::as_object)
        .ok_or("a document carries no received map")?;
    let mut lists = serde_json::Map::new();
    for (name, entries) in received {
        let entries = entries
            .as_array()
            .ok_or_else(|| format!("the received group {name} is not a list"))?;
        let mut kept: Vec<Value> = Vec::with_capacity(entries.len());
        let mut repeats = Repeats::<String>::new();
        for entry in entries {
            if !repeatable(name) {
                kept.push(entry.clone());
                continue;
            }
            // Two entries of one type carry the same four keys and nothing else,
            // so the canonical text of the whole entry is the whole published
            // form: same flags, same length, same body or same digest.
            let fingerprint = serde_json::to_string(entry)
                .map_err(|error| format!("a received entry does not print: {error}"))?;
            if repeats.keeps(fingerprint) {
                kept.push(entry.clone());
            }
        }
        object_order(&mut kept);
        lists.insert(name.clone(), Value::Array(kept));
    }
    Ok(json!({ "sent": sent, "received": lists }))
}

/// Regroup one received list by the object its entries name, each object's own
/// entries keeping the order the run sent them in and the objects themselves
/// ordered by their token. The sort is stable, so this is the whole of the
/// change: an entry that names no object keeps its place among the others that
/// name none, and a list where every entry names one object is untouched.
///
/// The order *across* objects is not a fact about either server. Two blocks
/// belonging to different objects travel in whichever datagram the sender's
/// batcher had room for, and the review of this row swapped the adjacent blocks
/// of two objects in the committed fixture and the comparison went red on a run
/// that had sent every byte of both. Each object's own sequence is a fact, so
/// it stays compared: reversing two blocks of one object is still a difference.
fn object_order(entries: &mut [Value]) {
    entries.sort_by_key(|entry| entry.get("object").and_then(Value::as_u64));
}

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../fixtures/attach")
}

/// The template number of a message id, as the fixture records it.
fn number(id: MsgId) -> u32 {
    match id {
        MsgId::High(n) | MsgId::Medium(n) => u32::from(n),
        MsgId::Low(n) => u32::from(n),
    }
}

/// The first line two documents differ on, for the error a mismatch reports.
/// Both texts come from [`extract`], which ends every document with a newline,
/// so two that agree line for line yet are unequal differ at the end only. They
/// are the [`compared`] views rather than the two documents, so the line it names
/// is a line of what the comparison read and not of the fixture on disk.
fn first_difference(stored: &str, mine: &str) -> String {
    let (want, got): (Vec<&str>, Vec<&str>) = (stored.lines().collect(), mine.lines().collect());
    for (index, (want, got)) in want.iter().zip(got.iter()).enumerate() {
        if want != got {
            return format!(
                "the first difference is at line {}: the fixture has {}, this run has {}",
                index + 1,
                want.trim(),
                got.trim()
            );
        }
    }
    if want.len() == got.len() {
        return format!(
            "the two agree on all {} lines and differ only at the end, {} bytes against {}",
            want.len(),
            stored.len(),
            mine.len()
        );
    }
    format!(
        "the fixture has {} lines and this run has {}",
        want.len(),
        got.len()
    )
}

/// Ids and local ids by order of first appearance, and the local ids that
/// belong to an avatar.
#[derive(Default)]
struct Tokens {
    uuids: BTreeMap<Uuid, Uuid>,
    locals: BTreeMap<u32, u32>,
    avatars: BTreeSet<u32>,
}

impl Tokens {
    /// The account becomes [`ACCOUNT`]; every other uuid becomes its order of
    /// first appearance. A nil id stays nil.
    fn uuid(&mut self, id: Uuid) -> Uuid {
        if id.is_nil() {
            return id;
        }
        let next = self.uuids.len() as u128;
        *self
            .uuids
            .entry(id)
            .or_insert_with(|| Uuid::from_u128(UUID_BASE + next))
    }

    fn local(&mut self, id: u32) -> u32 {
        if id == 0 {
            return id;
        }
        let next = self.locals.len() as u32;
        *self
            .locals
            .entry(id)
            .or_insert_with(|| LOCAL_BASE.wrapping_add(next))
    }

    fn is_avatar(&self, id: u32) -> bool {
        self.avatars.contains(&id)
    }

    /// Refuse past [`MAX_TOKENS`] distinct ids in all three maps together, and
    /// the ids the naming pass holds and has not handed out yet.
    ///
    /// Called once per datagram before it is decoded, so a capture that
    /// registers more than the bound is refused rather than read to the end.
    /// `pending` is [`Walk::name`]'s own count: an object it has surveyed but not
    /// yet named registers two ids when it is named, and each parent, sound and
    /// owner its blocks name registers one, so the bound covers the maps' whole
    /// rather than only what they hold and a survey cannot grow them past it. It
    /// counts an id the maps already hold as well, which over-counts where a
    /// block names one an earlier packet registered; the over-count is bounded by
    /// the candidate's own references and the bound is two orders of magnitude
    /// above anything a run reaches.
    fn room(&self, pending: usize) -> Result<(), String> {
        let registered = self.uuids.len() + self.locals.len() + self.avatars.len();
        let held = registered + pending;
        if held <= MAX_TOKENS {
            return Ok(());
        }
        ferroan_diag::refuse(
            ferroan_diag::LIVE_ATTACH_TOKENS,
            ferroan_diag::Kind::Hard,
            MAX_TOKENS as u64,
            held as u64,
            "attach comparator token maps",
        );
        Err(format!(
            "the capture registers {registered} distinct ids and the naming pass holds {pending} \
             more, {held} in all, past {} ({MAX_TOKENS}); this comparison does not read a capture \
             that large",
            ferroan_diag::LIVE_ATTACH_TOKENS
        ))
    }
}

/// One published entry.
///
/// An `ObjectUpdate` (12) datagram publishes **one entry per object block it
/// carries**, each naming the object its block belongs to, and every other
/// packet publishes one entry for the whole datagram and names no object. That
/// is what lets the comparison read objects rather than datagrams: the pin and
/// this side divide the same objects over their messages differently and no
/// viewer depends on the division, so a message boundary is not a fact about
/// either server and is not published as one. See the module doc.
struct Published {
    r#type: u32,
    flags: u8,
    /// The object this entry is that object's block: the block's local id after
    /// [`Tokens::local`], so both sides name the same object by the same number.
    /// `None` for the packets that are not object updates.
    object: Option<u32>,
    body: Vec<u8>,
}

impl Published {
    fn value(&self) -> Value {
        let mut entry = json!({
            "type": self.r#type,
            "flags": self.flags,
            "len": self.body.len(),
        });
        if let Some(object) = self.object {
            entry["object"] = json!(object);
        }
        if self.body.len() <= LITERAL {
            entry["body"] = json!(hex(&self.body));
        } else {
            entry["sha256"] = json!(hex(&Sha256::digest(&self.body)));
        }
        entry
    }
}

/// One object the window holds that nothing has named yet, and the digests of
/// the blocks it would publish.
///
/// [`Walk::name`] sorts these by [`Candidate::digests`] and hands out the
/// tokens in that order, so an object's name is a fact about its content and not
/// about the order the window arrived in.
struct Candidate {
    /// The object's own local id, as the capture carries it.
    local: u32,
    /// The object's own uuid, as the capture carries it.
    uuid: Uuid,
    /// The digest of each of the object's masked blocks, in the order the window
    /// carries them. The first is the sort key; the rest break a tie between two
    /// objects whose first blocks mask to the same digest, and two whose whole
    /// sequences are equal too cannot be told apart, so the stable sort leaves
    /// them in the order the window arrived in and arrival order is right for
    /// them.
    ///
    /// The sequence carries no exact repeat: [`Repeats`] is the comparison's own
    /// rule, asked here as it is asked at [`compared`], so a block the document
    /// lowers out never reached the sort that fixed the names.
    digests: Vec<[u8; 32]>,
    /// The exact repeats this object's sequence has already taken, keyed by
    /// [`RepeatKey`]: the whole normalised bytes of the block and not a digest of
    /// them, beside the parent, the owner and the sound the block names.
    ///
    /// The three ids are in the key and not in the bytes because the two readers
    /// disagree about them. [`masked_block`] collapses each to zero or to nil so
    /// the digest carries no id two runs do not share; the entry the comparison
    /// fingerprints carries each as a token. A key of the bytes alone therefore
    /// reads a cleared parent, a changed sound or a changed owner as an exact
    /// repeat of the block before it, and lowers it out of the sequence the names
    /// are sorted by while the document keeps it — and the two objects then tie
    /// on what is left, so the reversal of the window's arrival order moves their
    /// names. See [`RepeatKey`].
    repeats: Repeats<RepeatKey>,
    /// The local ids the object's blocks name as their parent, in the order the
    /// window carries them and once each.
    parents: Vec<u32>,
    /// The uuids the object's blocks name as their sound, likewise.
    sounds: Vec<Uuid>,
    /// The uuids the object's blocks name as their owner, likewise, the harness
    /// account among them excluded: [`Walk::alias`] publishes that as
    /// [`ACCOUNT`] and registers nothing for it.
    owners: Vec<Uuid>,
}

/// The walk: which local ids are the avatar's, which objects the window holds
/// and what they are named, then the packets in order.
struct Walk {
    tokens: Tokens,
    owner: Uuid,
}

impl Walk {
    /// The local ids of every avatar block in the whole capture, before the
    /// window opens. A decode failure here is skipped rather than fatal: this
    /// pass only decides which blocks to leave out, and the window's own reads
    /// are strict.
    fn avatar_locals(&mut self, udp: &[Record]) -> Result<(), String> {
        for record in udp.iter().filter(|record| record.kind == Kind::UdpOut) {
            self.tokens.room(0)?;
            let Ok(packet) = parse_packet(&record.bytes) else {
                continue;
            };
            if packet.id != ObjectUpdate::ID || packet.resent() {
                continue;
            }
            let Ok(update) = packet.decode::<ObjectUpdate>() else {
                continue;
            };
            for block in &update.object_data {
                if block.p_code == PCODE_AVATAR {
                    self.tokens.avatars.insert(block.id);
                }
            }
        }
        Ok(())
    }

    /// The naming pass: the whole window surveyed once, every object it holds
    /// that nothing has named yet collected, and the objects' tokens handed out
    /// in the order their masked blocks sort.
    ///
    /// A token handed out at first sight makes an object's name a fact about the
    /// run. Two objects whose blocks arrive in the other order are named the
    /// other way round, and the bodies they publish carry those names, so the
    /// review of this row reversed two unseen objects inside one `12`, keeping
    /// each block intact and each object's sequence unchanged, and the comparison
    /// went red on a run that had sent every byte of both. The digest the names
    /// are sorted by is of the **masked** block — the object's own uuid and local
    /// id, its parent's, its CRC and every uuid the walk has not tokenised yet
    /// are out of it — so it does not move when the arrival does, and the body
    /// then holds a name that does not depend on arrival.
    ///
    /// An object the `sent` list or an earlier entry has already named keeps the
    /// token it was given, because [`Tokens::local`] and [`Tokens::uuid`] hand
    /// out a token only where the maps hold none, and moving a name the module
    /// has already published would reorder bodies the window has written. It is
    /// still collected, and its digest still decides where it sits in the sort,
    /// because the ids its blocks name — a parent, a sound, an owner the maps do
    /// not hold — are registered under [`Tokens::room`]'s bound in that sorted
    /// order and not at first sight, and an order that depends on which object
    /// arrived first is the one this pass exists to remove.
    ///
    /// The pass reads the window through [`window`], the same function the walk
    /// reads it through, so neither can hold a window the other does not: a name
    /// handed out from one and a body published from the other would be names of
    /// two different windows. It registers what the sent list and the received
    /// packets that name no object carry — the item a `267` grants is the item
    /// the attachment's name value carries, and an id that already has a token
    /// stays in as its token — and registers the objects themselves only after
    /// the sort, because a registration made during the survey would hand a name
    /// to an object the sort has not placed yet.
    fn name(&mut self, udp: &[Record], window: &[usize]) -> Result<(), String> {
        self.announce(udp, window)?;
        let mut candidates: Vec<Candidate> = Vec::new();
        let mut rank: BTreeMap<u32, usize> = BTreeMap::new();
        let mut pending = 0usize;
        self.survey(udp, window, &mut candidates, &mut rank, &mut pending)?;
        // The digest of the first block is the sort key, and the whole masked
        // sequence breaks the tie between two objects whose first blocks are the
        // same. The sort is stable, so two objects the sequence cannot tell apart
        // keep the order the window arrived in, which is the only order left to
        // them.
        candidates.sort_by(|left, right| left.digests.cmp(&right.digests));
        // The objects' own names first, in that order, so each one's local token
        // is the rank its digest sorted it to.
        for candidate in &candidates {
            self.tokens.local(candidate.local);
            self.tokens.uuid(candidate.uuid);
        }
        // Then the ids the objects name and the walk would otherwise register at
        // first sight — a parent, a sound, an owner — in the objects' own sorted
        // order, so a run whose two objects arrived the other way round hands
        // them out the other way round too and not in arrival order.
        for candidate in &candidates {
            for parent in &candidate.parents {
                self.tokens.local(*parent);
            }
            for sound in &candidate.sounds {
                self.tokens.uuid(*sound);
            }
            for owner in &candidate.owners {
                self.tokens.uuid(*owner);
            }
        }
        Ok(())
    }

    /// The window's first sweep: every id the `sent` list and the received types
    /// that name no object announce, registered in arrival order and nothing
    /// else.
    ///
    /// It runs over the whole window before a single block is digested, and that
    /// is the whole of the change. A digest is a function of the ids the maps
    /// hold, and a map still filling hands a block a uuid a later packet has yet
    /// to name as the raw bytes it was drawn with — so an object's rank moved with
    /// a uuid no two runs share, and two runs of one scenario compared red on the
    /// same object states in the same arrival order. The review's first finding.
    /// An `AttachItemID` under an item the `396` ahead of it names was the case
    /// that showed it; every id any decoded field announces is now in the map
    /// before the first digest reads it.
    ///
    /// An object block is left out: its own local id and its own uuid are handed
    /// out after the sort, and a registration made here would name an object the
    /// sort has not placed yet.
    fn announce(&mut self, udp: &[Record], window: &[usize]) -> Result<(), String> {
        for at in window {
            self.tokens.room(0)?;
            let record = &udp[*at];
            let Ok(packet) = parse_packet(&record.bytes) else {
                continue;
            };
            if record.kind == Kind::UdpIn {
                if SENT.contains(&packet.id) {
                    self.sent(&packet, record)?;
                }
                continue;
            }
            if record.kind != Kind::UdpOut || !RECEIVED.contains(&packet.id) {
                continue;
            }
            if packet.id == ObjectUpdate::ID || packet.id == ObjectUpdateCompressed::ID {
                continue;
            }
            self.received(&packet, record)?;
        }
        Ok(())
    }

    /// The window's second sweep: the digest of every object block, with the map
    /// [`Walk::announce`] left complete.
    fn survey(
        &mut self,
        udp: &[Record],
        window: &[usize],
        candidates: &mut Vec<Candidate>,
        rank: &mut BTreeMap<u32, usize>,
        pending: &mut usize,
    ) -> Result<(), String> {
        for at in window {
            self.tokens.room(*pending)?;
            let record = &udp[*at];
            let Ok(packet) = parse_packet(&record.bytes) else {
                continue;
            };
            if record.kind != Kind::UdpOut || !RECEIVED.contains(&packet.id) {
                continue;
            }
            if packet.id == ObjectUpdate::ID {
                self.survey_full(&packet, record, candidates, rank, pending)?;
            } else if packet.id == ObjectUpdateCompressed::ID {
                self.survey_compressed(&packet, record, candidates, rank, pending)?;
            }
        }
        Ok(())
    }

    /// One `ObjectUpdate` datagram, surveyed for the naming pass: the digest of
    /// every block of every object the window has not named yet, and the ids
    /// those blocks name. Nothing is registered here.
    fn survey_full(
        &mut self,
        packet: &IncomingPacket,
        record: &Record,
        candidates: &mut Vec<Candidate>,
        rank: &mut BTreeMap<u32, usize>,
        pending: &mut usize,
    ) -> Result<(), String> {
        let mut update = decode_original::<ObjectUpdate>(packet, &record.bytes)?;
        update.region_data.region_handle = 0;
        update.region_data.time_dilation = u16::MAX;
        // The same one rule the publishing walk applies, read through the same
        // set [`Walk::avatar_locals`] filled: an avatar's block is not an object
        // the comparison publishes, so it is not an object the comparison names.
        update
            .object_data
            .retain(|block| !self.tokens.is_avatar(block.id));
        for block in &update.object_data {
            let normalised = masked_block(block, &update.region_data, &self.tokens, self.owner);
            let digest = digest32(&normalised);
            let at = match rank.get(&block.id) {
                Some(at) => *at,
                None => {
                    let at = candidates.len();
                    candidates.push(Candidate {
                        local: block.id,
                        uuid: block.full_id,
                        digests: Vec::new(),
                        repeats: Repeats::new(),
                        parents: Vec::new(),
                        sounds: Vec::new(),
                        owners: Vec::new(),
                    });
                    rank.insert(block.id, at);
                    // Its own local id and its own uuid, neither of which the
                    // maps hold yet.
                    *pending += 2;
                    at
                }
            };
            // The comparison's own rule, asked of the block instead of the entry
            // it publishes: a repeat the document lowers out does not reach the
            // sequence the names are sorted by. The key carries the three ids the
            // block names beside the normalised bytes, because the entry the
            // comparison fingerprints carries all three as tokens and the bytes
            // collapse each of them — see [`RepeatKey`].
            if candidates[at].repeats.keeps(RepeatKey {
                bytes: normalised,
                parent: block.parent_id,
                owner: block.owner_id,
                sound: block.sound,
            }) {
                candidates[at].digests.push(digest);
            }
            self.survey_named(
                candidates,
                at,
                block.parent_id,
                block.sound,
                block.owner_id,
                pending,
            );
        }
        Ok(())
    }

    /// One `ObjectUpdateCompressed` datagram, surveyed for the naming pass. A
    /// compressed block names its object in the head of its data rather than in
    /// decoded fields, so the masking takes the uuid, the local id, the CRC and
    /// the parent out of those bytes, at the offsets [`Walk::compressed_blocks`]
    /// writes them to.
    fn survey_compressed(
        &mut self,
        packet: &IncomingPacket,
        record: &Record,
        candidates: &mut Vec<Candidate>,
        rank: &mut BTreeMap<u32, usize>,
        pending: &mut usize,
    ) -> Result<(), String> {
        let mut update = decode_original::<ObjectUpdateCompressed>(packet, &record.bytes)?;
        update.region_data.region_handle = 0;
        update.region_data.time_dilation = u16::MAX;
        for block in &update.object_data {
            let (uuid, local) = compressed_head(&block.data)?;
            let parent = compressed_parent(&block.data)?.map(|at| compressed_u32(&block.data, at));
            let parent = parent.transpose()?;
            let digest = digest32(&masked_compressed(
                block,
                &update.region_data,
                &self.tokens,
            )?);
            let at = match rank.get(&local) {
                Some(at) => *at,
                None => {
                    let at = candidates.len();
                    candidates.push(Candidate {
                        local,
                        uuid,
                        digests: Vec::new(),
                        repeats: Repeats::new(),
                        parents: Vec::new(),
                        sounds: Vec::new(),
                        owners: Vec::new(),
                    });
                    rank.insert(local, at);
                    *pending += 2;
                    at
                }
            };
            // The comparison's exact-repeat rule is not asked here. It covers
            // `12` and `16` and nothing else, so a `13` keeps every block it
            // carries in the document and would keep every block it carries here:
            // asking the rule of a type it does not cover would be a rule of this
            // pass's own, which is the drift the ranking exists to stop.
            candidates[at].digests.push(digest);
            // A compressed block carries no sound and no owner field the
            // comparator decodes: the pin packs them into the data the walk reads
            // as bytes, and [`scan`] replaces a uuid inside those bytes rather
            // than registering one.
            if let Some(parent) = parent {
                self.survey_named(candidates, at, parent, Uuid::nil(), Uuid::nil(), pending);
            }
        }
        Ok(())
    }

    /// One id an object's block names, collected once per object and counted
    /// against the bound only while the maps do not hold it.
    ///
    /// The harness account is not collected: [`Walk::alias`] publishes it as
    /// [`ACCOUNT`] and registers nothing for it, so counting it would bound an id
    /// the maps never hold.
    fn survey_named(
        &mut self,
        candidates: &mut [Candidate],
        at: usize,
        parent: u32,
        sound: Uuid,
        owner: Uuid,
        pending: &mut usize,
    ) {
        if parent != 0
            && !candidates[at].parents.contains(&parent)
            && !self.tokens.locals.contains_key(&parent)
        {
            candidates[at].parents.push(parent);
            *pending += 1;
        }
        if !sound.is_nil()
            && !candidates[at].sounds.contains(&sound)
            && !self.tokens.uuids.contains_key(&sound)
        {
            candidates[at].sounds.push(sound);
            *pending += 1;
        }
        if owner != self.owner
            && !owner.is_nil()
            && !candidates[at].owners.contains(&owner)
            && !self.tokens.uuids.contains_key(&owner)
        {
            candidates[at].owners.push(owner);
            *pending += 1;
        }
    }

    fn alias(&mut self, id: Uuid) -> Uuid {
        if id == self.owner {
            ACCOUNT
        } else {
            self.tokens.uuid(id)
        }
    }

    fn publish(&self, packet: &IncomingPacket, body: Vec<u8>) -> Published {
        Published {
            r#type: number(packet.id),
            flags: packet.flags & PUBLISHED,
            object: None,
            body,
        }
    }

    /// One `ObjectUpdate` datagram, apart into the object blocks it carries.
    ///
    /// The pin rezzes two attachments inside one handler call and the batcher
    /// sends both blocks in one datagram, while this side sends one rez job per
    /// attachment and each awaits its item and its asset before the frame rezzes
    /// it, so the two land in different drains and arrive as two datagrams of
    /// one block each. Neither division is a fact about either server: no viewer
    /// depends on how the object blocks are divided over the messages, the pin's
    /// own division is not the same in every run, and the batchers of the two
    /// sides split at the same 900 zero-coded bytes (`LLClientView.cs`
    /// 5342–5431). So each block is published on its own, re-encoded as the only
    /// block of a message under the same masked region data, which is the whole
    /// of that block's bytes plus a constant header. The comparison then reads
    /// the objects and not the messages, and the number of messages and their
    /// lengths drop out of it.
    fn object_update_blocks(
        &mut self,
        packet: &IncomingPacket,
        record: &Record,
    ) -> Result<Vec<Published>, String> {
        let mut update = decode_original::<ObjectUpdate>(packet, &record.bytes)?;
        update.region_data.region_handle = 0;
        update.region_data.time_dilation = u16::MAX;
        // One rule, not two. `Walk::avatar_locals` has already registered
        // every local id that carried `PCode.Avatar` anywhere in the
        // capture, and it reads a strict superset of what this path reads, so
        // a block reaching here with that p_code is in the set already and a
        // second test of the p_code could drop nothing the first did not.
        update
            .object_data
            .retain(|block| !self.tokens.is_avatar(block.id));
        if update.object_data.is_empty() {
            return Ok(Vec::new());
        }
        let region_data = update.region_data.clone();
        let mut blocks = Vec::with_capacity(update.object_data.len());
        for mut block in update.object_data {
            block.id = self.tokens.local(block.id);
            // The pin's block CRC is `SceneObjectPart.PseudoCRC`, seeded from
            // `DateTime.UtcNow.Ticks` and incremented on every mutation
            // (SceneObjectPart.cs:463, 3248; written into the block at
            // LLClientView.cs:7717). It is a time, so it leaves with the ids.
            block.crc = 0;
            // Read before [`Tokens::uuid`] overwrites the field with the token: the
            // mask below asks which uuid the name value carries and needs the id as
            // the capture carried it to answer.
            let own = block.full_id;
            block.full_id = self.tokens.uuid(block.full_id);
            block.parent_id = self.tokens.local(block.parent_id);
            block.owner_id = self.alias(block.owner_id);
            block.sound = self.tokens.uuid(block.sound);
            // The same mask the ranking puts on the same field, before the same
            // [`scan`]. The pin writes the inventory item uuid into the name value
            // as text at `LLClientView.cs` 7687, and an item the window names
            // nowhere is therefore a uuid drawn per run that [`scan`] — which walks
            // the ids the maps hold and cannot find one it does not hold — would
            // leave raw in the body. [`masked_block`] masks it, so two runs of one
            // scenario digested one digest and published two bodies. Masking here
            // carries the same value through: [`UNNAMED_UUID`] where the item has
            // no name, and the token it publishes under where it has one, because
            // [`mask_unnamed_uuids`] leaves a registered id for this `scan`.
            //
            // The third argument is the ranking's [`SELF_UUID`] arm and it cannot
            // fire here: the line above registered the object's own uuid, so the
            // registered arm answers first and `scan` writes the token. That is the
            // relationship the review asked publication to preserve rather than to
            // change — a root the pin wrote its own part uuid into at 7685 publishes
            // that uuid as its own token, and a root it wrote an unnamed item's into
            // at 7687 publishes [`UNNAMED_UUID`], so the two forms stay
            // distinguishable in the body exactly as the ranking now keeps them in
            // the digest. The argument is passed and not hard-coded nil so that one
            // function answers the question for both passes.
            mask_unnamed_uuids(&mut block.name_value, &self.tokens, own);
            for blob in [
                &mut block.object_data,
                &mut block.texture_entry,
                &mut block.texture_anim,
                &mut block.name_value,
                &mut block.text,
                &mut block.text_color,
                &mut block.media_url,
                &mut block.ps_block,
                &mut block.extra_params,
                &mut block.data,
            ] {
                scan(blob, &self.tokens);
            }
            // The object this block belongs to, read after the masking so both
            // sides name it by the same token. A packet whose blocks were all
            // dropped went above, and `omitted_trailing_blocks` is neither
            // published nor masked, so a split message carries 0 as the whole
            // list it holds is complete.
            blocks.push(Published {
                r#type: number(packet.id),
                flags: packet.flags & PUBLISHED,
                object: Some(block.id),
                body: body(&ObjectUpdate {
                    region_data: region_data.clone(),
                    object_data: vec![block],
                    omitted_trailing_blocks: 0,
                }),
            });
        }
        Ok(blocks)
    }

    /// One `ObjectUpdateCompressed` datagram, apart into the blocks it carries.
    ///
    /// The pin's `CreateCompressedUpdateBlockZC` writes the part uuid and the
    /// local id into the block's data ahead of every other field — trees and
    /// grass at `LLClientView.cs` 8167–8168 and the general branch at
    /// 8329–8330, at Pin10 `7dbaf74dd6` — so a compressed block names its object
    /// exactly as a full one does and is published one entry per block under the
    /// same rule: re-encoded as the only block of a message under the same masked
    /// region data, which is the whole of that block's bytes plus a constant
    /// header. Everything the block carries past those fields is the pin's own
    /// packed form and is read as bytes; only the ids it names and its
    /// `PseudoCRC` are masked, as they are in a full block. One of the ids it
    /// names is the parent: the general branch writes the parent part's local id
    /// into the block at `LLClientView.cs` 8355 under a `HasParent` flag set from
    /// the same test, so [`Walk::compressed_blocks`] maps it through the local
    /// token map exactly as [`Walk::object_update_blocks`] maps `parent_id`.
    ///
    /// No avatar filter runs here. The pin's compressed path iterates
    /// `compressedUpdates`, a list of `SceneObjectPart` entities
    /// (`LLClientView.cs` 5461–5472), and an avatar is not a `SceneObjectPart`,
    /// so a compressed block never carries one and [`Walk::avatar_locals`], which
    /// reads only full updates, has nothing to have registered for it.
    fn compressed_blocks(
        &mut self,
        packet: &IncomingPacket,
        record: &Record,
    ) -> Result<Vec<Published>, String> {
        let mut update = decode_original::<ObjectUpdateCompressed>(packet, &record.bytes)?;
        update.region_data.region_handle = 0;
        update.region_data.time_dilation = u16::MAX;
        if update.object_data.is_empty() {
            return Ok(Vec::new());
        }
        let region_data = update.region_data.clone();
        let mut blocks = Vec::with_capacity(update.object_data.len());
        for mut block in update.object_data {
            // Every field below is read out of the block's data, which a capture
            // sizes, so the length is checked before any of it is sliced.
            let (uuid, local) = compressed_head(&block.data)?;
            let token = self.tokens.uuid(uuid);
            let object = self.tokens.local(local);
            block.data[..COMPRESSED_LOCAL_AT].copy_from_slice(token.as_bytes());
            block.data[COMPRESSED_LOCAL_AT..COMPRESSED_LOCAL_AT + 4]
                .copy_from_slice(&object.to_le_bytes());
            block.data[COMPRESSED_CRC_AT..COMPRESSED_HEAD].fill(0);
            // The parent the block belongs to, mapped as a full block's
            // `parent_id` is above: the pin writes the parent part's own local id
            // at `LLClientView.cs` 8355, so an id left standing here is a
            // run-specific number compared as payload. Mapped before [`scan`], as
            // the full path maps it before it scans, and the flags decide whether
            // the field is there at all.
            if let Some(at) = compressed_parent(&block.data)? {
                let parent = compressed_u32(&block.data, at)?;
                let parent_token = self.tokens.local(parent);
                block.data[at..at + 4].copy_from_slice(&parent_token.to_le_bytes());
            }
            scan(&mut block.data, &self.tokens);
            blocks.push(Published {
                r#type: number(packet.id),
                flags: packet.flags & PUBLISHED,
                object: Some(object),
                body: body(&ObjectUpdateCompressed {
                    region_data: region_data.clone(),
                    object_data: vec![block],
                    // As in [`Walk::object_update_blocks`]: the count describes
                    // the datagram the sender wrote and not this re-encoding of
                    // one block, and the generated encoder writes no omitted
                    // count for a message that carries blocks, so 0 is both the
                    // honest value here and the one that re-encodes.
                    omitted_trailing_blocks: 0,
                }),
            });
        }
        Ok(blocks)
    }

    fn sent(&mut self, packet: &IncomingPacket, record: &Record) -> Result<Published, String> {
        let body = if packet.id == RezSingleAttachmentFromInv::ID {
            let mut message = decode_original::<RezSingleAttachmentFromInv>(packet, &record.bytes)?;
            message.agent_data.agent_id = self.alias(message.agent_data.agent_id);
            message.agent_data.session_id = self.tokens.uuid(message.agent_data.session_id);
            message.object_data.item_id = self.tokens.uuid(message.object_data.item_id);
            message.object_data.owner_id = self.alias(message.object_data.owner_id);
            body(&message)
        } else if packet.id == ObjectDetach::ID {
            let mut message = decode_original::<ObjectDetach>(packet, &record.bytes)?;
            message.agent_data.agent_id = self.alias(message.agent_data.agent_id);
            message.agent_data.session_id = self.tokens.uuid(message.agent_data.session_id);
            for block in &mut message.object_data {
                block.object_local_id = self.tokens.local(block.object_local_id);
            }
            body(&message)
        } else if packet.id == RezMultipleAttachmentsFromInv::ID {
            let mut message =
                decode_original::<RezMultipleAttachmentsFromInv>(packet, &record.bytes)?;
            message.agent_data.agent_id = self.alias(message.agent_data.agent_id);
            message.agent_data.session_id = self.tokens.uuid(message.agent_data.session_id);
            message.header_data.compound_msg_id =
                self.tokens.uuid(message.header_data.compound_msg_id);
            for block in &mut message.object_data {
                block.item_id = self.tokens.uuid(block.item_id);
                block.owner_id = self.alias(block.owner_id);
            }
            body(&message)
        } else if packet.id == DetachAttachmentIntoInv::ID {
            let mut message = decode_original::<DetachAttachmentIntoInv>(packet, &record.bytes)?;
            message.object_data.agent_id = self.alias(message.object_data.agent_id);
            message.object_data.item_id = self.tokens.uuid(message.object_data.item_id);
            body(&message)
        } else if packet.id == ObjectDrop::ID {
            let mut message = decode_original::<ObjectDrop>(packet, &record.bytes)?;
            message.agent_data.agent_id = self.alias(message.agent_data.agent_id);
            message.agent_data.session_id = self.tokens.uuid(message.agent_data.session_id);
            for block in &mut message.object_data {
                block.object_local_id = self.tokens.local(block.object_local_id);
            }
            body(&message)
        } else if packet.id == ObjectAttach::ID {
            let mut message = decode_original::<ObjectAttach>(packet, &record.bytes)?;
            message.agent_data.agent_id = self.alias(message.agent_data.agent_id);
            message.agent_data.session_id = self.tokens.uuid(message.agent_data.session_id);
            for block in &mut message.object_data {
                block.object_local_id = self.tokens.local(block.object_local_id);
            }
            body(&message)
        } else {
            return Err(format!(
                "packet {} is in the sent set and has no reader",
                number(packet.id)
            ));
        };
        Ok(self.publish(packet, body))
    }

    fn received(
        &mut self,
        packet: &IncomingPacket,
        record: &Record,
    ) -> Result<Vec<Published>, String> {
        if packet.id == ObjectUpdate::ID {
            return self.object_update_blocks(packet, record);
        }
        if packet.id == ObjectUpdateCompressed::ID {
            return self.compressed_blocks(packet, record);
        }
        let body = if packet.id == ImprovedTerseObjectUpdate::ID {
            let mut update = decode_original::<ImprovedTerseObjectUpdate>(packet, &record.bytes)?;
            for block in &update.object_data {
                if block.data.len() < LOCAL_AT {
                    return Err(format!(
                        "a terse block carries {} bytes, below the {} a local id needs",
                        block.data.len(),
                        LOCAL_AT
                    ));
                }
            }
            update.region_data.region_handle = 0;
            update.region_data.time_dilation = u16::MAX;
            update
                .object_data
                .retain(|block| !self.tokens.is_avatar(local_at(&block.data)));
            if update.object_data.is_empty() {
                return Ok(Vec::new());
            }
            for block in &mut update.object_data {
                let local = local_at(&block.data);
                block.data[..LOCAL_AT].copy_from_slice(&self.tokens.local(local).to_le_bytes());
                scan(&mut block.data, &self.tokens);
                scan(&mut block.texture_entry, &self.tokens);
            }
            body(&update)
        } else if packet.id == KillObject::ID {
            let mut kill = decode_original::<KillObject>(packet, &record.bytes)?;
            for block in &mut kill.object_data {
                block.id = self.tokens.local(block.id);
            }
            body(&kill)
        } else if packet.id == AgentAlertMessage::ID {
            let mut alert = decode_original::<AgentAlertMessage>(packet, &record.bytes)?;
            alert.agent_data.agent_id = self.alias(alert.agent_data.agent_id);
            scan(&mut alert.alert_data.message, &self.tokens);
            body(&alert)
        } else if packet.id == ClearFollowCamProperties::ID {
            let mut clear = decode_original::<ClearFollowCamProperties>(packet, &record.bytes)?;
            clear.object_data.object_id = self.tokens.uuid(clear.object_data.object_id);
            body(&clear)
        } else if packet.id == UpdateCreateInventoryItem::ID {
            let mut created = decode_original::<UpdateCreateInventoryItem>(packet, &record.bytes)?;
            created.agent_data.agent_id = self.alias(created.agent_data.agent_id);
            created.agent_data.transaction_id = self.tokens.uuid(created.agent_data.transaction_id);
            for entry in &mut created.inventory_data {
                entry.item_id = self.tokens.uuid(entry.item_id);
                entry.folder_id = self.tokens.uuid(entry.folder_id);
                entry.creator_id = self.tokens.uuid(entry.creator_id);
                entry.owner_id = self.alias(entry.owner_id);
                entry.group_id = self.tokens.uuid(entry.group_id);
                entry.asset_id = self.tokens.uuid(entry.asset_id);
                // A wall clock, not something the module decided.
                entry.creation_date = 0;
                // The pin's CRC over the block is a checksum of the ids above
                // (LLClientView.cs:2908-2915, `Helpers.InventoryCRC`), so it
                // moves whenever they do and says nothing the ids do not.
                entry.crc = 0;
                scan(&mut entry.name, &self.tokens);
                scan(&mut entry.description, &self.tokens);
            }
            body(&created)
        } else if packet.id == RemoveInventoryItem::ID {
            let mut removed = decode_original::<RemoveInventoryItem>(packet, &record.bytes)?;
            removed.agent_data.agent_id = self.alias(removed.agent_data.agent_id);
            removed.agent_data.session_id = self.tokens.uuid(removed.agent_data.session_id);
            for entry in &mut removed.inventory_data {
                entry.item_id = self.tokens.uuid(entry.item_id);
            }
            body(&removed)
        } else {
            return Err(format!(
                "packet {} is in the received set and has no reader",
                number(packet.id)
            ));
        };
        Ok(vec![self.publish(packet, body)])
    }
}

/// The local id at the head of a terse block. A block too short to hold one
/// reads as 0, which no run assigns.
fn local_at(data: &[u8]) -> u32 {
    if data.len() < LOCAL_AT {
        return 0;
    }
    u32::from_le_bytes([data[0], data[1], data[2], data[3]])
}

/// The part uuid and the local id at the head of a compressed block's data, in
/// the order the pin writes them (`LLClientView.cs` 8167–8168 and 8329–8330).
///
/// A capture is external input, so the length is checked before anything is
/// sliced: [`COMPRESSED_HEAD`] covers the uuid, the local id, the pcode, the
/// state and the `PseudoCRC`, which is every field the masking in
/// [`Walk::compressed_blocks`] writes into the block. A block too short is
/// refused by name rather than read past.
fn compressed_head(data: &[u8]) -> Result<(Uuid, u32), String> {
    if data.len() < COMPRESSED_HEAD {
        return Err(format!(
            "a compressed block carries {} bytes, below the {} its uuid, local id, pcode, \
             state and PseudoCRC need",
            data.len(),
            COMPRESSED_HEAD
        ));
    }
    let uuid =
        Uuid::from_slice(&data[COMPRESSED_UUID_AT..COMPRESSED_LOCAL_AT]).map_err(|error| {
            format!("a compressed block's first sixteen bytes are not a uuid: {error}")
        })?;
    let local = u32::from_le_bytes([
        data[COMPRESSED_LOCAL_AT],
        data[COMPRESSED_LOCAL_AT + 1],
        data[COMPRESSED_LOCAL_AT + 2],
        data[COMPRESSED_LOCAL_AT + 3],
    ]);
    Ok((uuid, local))
}

/// One little-endian u32 out of a compressed block's data, bounds-checked.
fn compressed_u32(data: &[u8], at: usize) -> Result<u32, String> {
    let Some(bytes) = data.get(at..at + 4) else {
        return Err(format!(
            "a compressed block carries {} bytes and the field at {at} needs {}",
            data.len(),
            at + 4
        ));
    };
    Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

/// Where an `ObjectUpdateCompressed` block's optional parent field sits, or
/// `None` when the block carries no parent.
///
/// `CompressedFlags.HasParent` is set from the same `part.ParentID != 0` test
/// that writes the field (`LLClientView.cs` 8262–8266 and 8353–8355 at Pin10
/// `7dbaf74dd6`), so the flag says whether the four bytes are there, and
/// `HasAngularVelocity` moves them twelve bytes later because the pin writes the
/// vector between the owner and the parent (8349–8351). Nothing written after the
/// parent moves it: text, media URL, particles, sound and the name values all
/// follow (8357 onward).
///
/// The trees-and-grass branch writes `CompressedFlags.Tree` alone (8186) and
/// returns without a parent field at all (8190), and `Tree` carries no
/// `HasParent` bit (7870 against 7878), so the flag test excludes it without the
/// pcode and length test `xtask/src/prim_compressed.rs`'s `redact` needs. That
/// test is not
/// decoration: read naively at [`COMPRESSED_PARENT_AT`], the tree at
/// `fixtures/prim-compressed/part-3.bin` answers 4, which is the state byte the
/// branch writes there and not a parent.
///
/// A capture is external input, so the length is checked before anything is
/// sliced and a block whose flags promise a field it does not reach is refused by
/// name rather than read past.
fn compressed_parent(data: &[u8]) -> Result<Option<usize>, String> {
    let flags = compressed_u32(data, COMPRESSED_FLAGS_AT)?;
    if flags & COMPRESSED_HAS_PARENT == 0 {
        return Ok(None);
    }
    let mut at = COMPRESSED_PARENT_AT;
    if flags & COMPRESSED_HAS_ANGULAR_VELOCITY != 0 {
        at += COMPRESSED_ANGULAR_VELOCITY;
    }
    if data.len() < at + 4 {
        return Err(format!(
            "a compressed block carries {} bytes and its flags say a parent sits at {at}, which \
             the block does not reach",
            data.len()
        ));
    }
    Ok(Some(at))
}

fn body<M: Msg>(message: &M) -> Vec<u8> {
    let mut writer = Writer::new();
    message.encode_body(&mut writer);
    writer.buf
}

/// The SHA-256 of a masked block, the form [`Candidate::digests`] sorts by.
fn digest32(bytes: &[u8]) -> [u8; 32] {
    let mut digest = Sha256::digest(bytes);
    let mut out = [0u8; 32];
    out.copy_from_slice(digest.as_mut());
    out
}

/// A uuid as the naming pass reads it: the token for an id something earlier in
/// the window already named, and nil for one it has not.
///
/// Nil rather than a fresh token, because a token handed out here would be a
/// token the sort has not placed yet — which is the defect this masking exists to
/// keep out of the digest.
fn token_or_nil(id: Uuid, tokens: &Tokens) -> Uuid {
    tokens.uuids.get(&id).copied().unwrap_or(Uuid::nil())
}

/// One full block's bytes as the naming pass digests them: the block alone,
/// re-encoded as the only block of a message under the same masked region data
/// the published entry carries, with every run-specific value masked and nothing
/// registered.
///
/// This is [`Walk::object_update_blocks`]'s masking with the object's own name
/// left out of it, which is what makes the digest a function of the block's
/// content and not of the order the window arrived in: the object's own uuid and
/// local id, its parent's local id, its CRC and every uuid the window has not
/// named yet are out, and an id that already has a token stays in as its token —
/// the item id in the attachment's name value among them, which the `sent` list
/// named before the window's object blocks were read. The region data is the
/// walk's masked copy, so the handle and the dilation are out of it too and the
/// digest is comparable between two runs of one region boot.
///
/// "Out" for the object's own uuid means out as *bytes*, and not out of the
/// digest's account of it: a name value that carries the object's own uuid leaves
/// as [`SELF_UUID`], so the ranking can tell a root the pin wrote its own part uuid
/// into (`LLClientView.cs` 7685) from one it wrote an inventory item's into (7687)
/// without either raw uuid reaching a rank. See [`mask_unnamed_uuids`].
///
/// Three of the values it puts out — the parent, the owner and the sound — are
/// values the published entry carries as *tokens*, so these bytes alone cannot
/// tell two blocks of one object that differ in any of them apart. [`RepeatKey`]
/// carries the three ids beside them, and the review's two findings of 29 December
/// are the two halves of that: the ranking asked of the bytes without them, and
/// the name value masked here and not there.
fn masked_block(
    block: &object_update::ObjectData,
    region_data: &object_update::RegionData,
    tokens: &Tokens,
    owner: Uuid,
) -> Vec<u8> {
    let mut block = block.clone();
    block.id = 0;
    // A time, so it leaves with the ids as it does in the published body.
    block.crc = 0;
    // Read before the field goes out with the ids: [`mask_unnamed_uuids`] below
    // needs the object's own uuid to tell a name value that names this block from
    // one that names nothing, and this is the last line that can still read it.
    let own = block.full_id;
    block.full_id = Uuid::nil();
    block.parent_id = 0;
    // The owner the way [`Walk::alias`] publishes it, and the sound the way
    // [`Walk::object_update_blocks`] masks it: a token where the window has one
    // and nil where it has not.
    block.owner_id = if block.owner_id == owner {
        ACCOUNT
    } else {
        token_or_nil(block.owner_id, tokens)
    };
    block.sound = token_or_nil(block.sound, tokens);
    // Before [`scan`], while the id is still the id and not the token it may
    // publish under: an item uuid the window has not named leaves as
    // [`UNNAMED_UUID`] rather than as the bytes it was drawn with, and a name
    // value carrying this block's own uuid leaves as [`SELF_UUID`] rather than as
    // either that or the raw uuid.
    mask_unnamed_uuids(&mut block.name_value, tokens, own);
    for blob in [
        &mut block.object_data,
        &mut block.texture_entry,
        &mut block.texture_anim,
        &mut block.name_value,
        &mut block.text,
        &mut block.text_color,
        &mut block.media_url,
        &mut block.ps_block,
        &mut block.extra_params,
        &mut block.data,
    ] {
        scan(blob, tokens);
    }
    body(&ObjectUpdate {
        region_data: region_data.clone(),
        object_data: vec![block],
        omitted_trailing_blocks: 0,
    })
}

/// One compressed block's bytes as the naming pass digests them, the head the
/// pin writes masked as [`Walk::compressed_blocks`] masks it and nothing
/// registered.
///
/// The pcode and the state bytes between the local id and the CRC are the object
/// and stay, as they do in the published entry; the parent the flags place goes
/// out with the ids the object's own local id does.
fn masked_compressed(
    block: &object_update_compressed::ObjectData,
    region_data: &object_update_compressed::RegionData,
    tokens: &Tokens,
) -> Result<Vec<u8>, String> {
    // The head's length is checked before any of it is sliced, as it is in
    // [`Walk::compressed_blocks`].
    compressed_head(&block.data)?;
    let mut block = block.clone();
    block.data[..COMPRESSED_LOCAL_AT].fill(0);
    block.data[COMPRESSED_LOCAL_AT..COMPRESSED_LOCAL_AT + 4].fill(0);
    block.data[COMPRESSED_CRC_AT..COMPRESSED_HEAD].fill(0);
    if let Some(at) = compressed_parent(&block.data)? {
        block.data[at..at + 4].fill(0);
    }
    scan(&mut block.data, tokens);
    Ok(body(&ObjectUpdateCompressed {
        region_data: region_data.clone(),
        object_data: vec![block],
        omitted_trailing_blocks: 0,
    }))
}

/// Replace every registered uuid inside an opaque blob, in the wire's
/// sixteen-byte form and in the hyphenated text form a name or a description
/// carries. The tokens are the same width as the ids they replace, so a
/// replacement cannot shift a length.
fn scan(blob: &mut Vec<u8>, tokens: &Tokens) {
    for (id, token) in &tokens.uuids {
        replace_all(blob, id.as_bytes(), token.as_bytes());
        let text = id.hyphenated().to_string();
        let token = token.hyphenated().to_string();
        replace_all(blob, text.as_bytes(), token.as_bytes());
    }
}

fn replace_all(blob: &mut Vec<u8>, from: &[u8], to: &[u8]) {
    if from.is_empty() || from.len() != to.len() {
        return;
    }
    let mut at = 0;
    while let Some(found) = find(blob, at, from) {
        blob.splice(found..found + from.len(), to.iter().copied());
        at = found + to.len();
    }
}

fn find(blob: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    if blob.len() < needle.len() || from > blob.len() - needle.len() {
        return None;
    }
    (from..=blob.len() - needle.len()).find(|&at| &blob[at..at + needle.len()] == needle)
}

/// The one value the ranking gives a uuid the window has not named.
///
/// Nil, the value [`token_or_nil`] already gives an owner or a sound the maps do
/// not hold. A token handed out here would be a token the sort has not placed
/// yet, which is the defect the masking exists to keep out of the digest, and any
/// function of the raw uuid would carry bytes drawn per run: the review's first
/// finding, where an `AttachItemID` under an item a later request names left its
/// raw uuid in the digest, moved the object's rank with a uuid no two runs share,
/// and compared two runs of one scenario red on the same object states in the
/// same arrival order.
///
/// It is the same width as the uuid it replaces, so a replacement cannot shift a
/// length, and it is the same value every unnamed id takes: two ids the window
/// has named nothing with are one id as far as the ranking is concerned, which is
/// what "one stable masked value" asks for and what a per-uuid mask could not be.
const UNNAMED_UUID: &str = "00000000-0000-0000-0000-000000000000";

/// The one value the ranking gives a uuid a name value carries that is the
/// block's **own** object uuid.
///
/// [`UNNAMED_UUID`] answers "an id nothing in the window has named", and the pin
/// writes two different kinds of unnamed uuid into the same field: the group's own
/// part uuid when `FromItemID.IsZero()` (`LLClientView.cs` 7685) and the inventory
/// item's otherwise (7687), inside `IsAttachment` at 7680 and `IsRoot` at 7682.
/// Both reach the mask unnamed — the naming pass registers an object's own uuid
/// only after it has sorted, and an item no packet names is unnamed by
/// construction — so one value for both collapses the two forms into one digest.
/// Two roots that differ only in which form they carry then tie, take their names
/// in arrival order at [`Walk::name`]'s stable sort, and publish *differently*,
/// because publication consults the expanded map where the first root's own uuid
/// is registered and leaves as its token while the second leaves as
/// [`UNNAMED_UUID`]. Reversing the two blocks in one datagram moves the document
/// on a run that sent every byte of both.
///
/// A second fixed value and not the raw uuid, because the raw uuid is drawn per
/// run and a rank that moves with it is the review's first finding of 29 December;
/// and not the token the block publishes under, because that token does not exist
/// while the sort is still deciding the order that would assign it — which is the
/// whole reason the field is masked at all. Fixed, so every run writes the same
/// bytes; and the bit complement of [`UNNAMED_UUID`], so the two forms stay
/// distinguishable in the digest as the body already keeps them.
///
/// The same width as [`UNNAMED_UUID`], which [`uuid_run`] reads the field at and
/// [`mask_unnamed_uuids`] splices over: `the_two_mask_values_are_one_width` holds
/// it, because a wider value would shift every byte after it in the name value.
const SELF_UUID: &str = "ffffffff-ffff-ffff-ffff-ffffffffffff";

/// Replace every uuid inside a name value that no id in the window has named with
/// [`UNNAMED_UUID`], and leave every one that has been named for [`scan`].
///
/// `own` is the uuid of the object the block belongs to, read before the field
/// carrying it is masked or nilled, and a name value that carries it takes
/// [`SELF_UUID`] instead — see that constant. It cannot fire where the id is
/// already registered, which is where the publishing walk calls this: `Tokens::uuid`
/// has handed the object's own uuid its token by then, so the registered arm below
/// answers first and [`scan`] writes the token, which is the form the body has
/// always carried. A nil `own` — a block naming no object — takes neither arm.
///
/// [`scan`] walks the ids the maps hold and cannot find one it does not hold, so
/// an item uuid a later packet names would reach the digest raw. A name value is
/// the one blob the region writes a uuid into and it writes it as text —
/// `AttachItemID STRING RW SV <uuid>` at `crates/ferroan-scene/src/prim_update.rs`
/// 288, the pin writing the same key — and text is the one form a uuid can be
/// recognised in without an id to look for. A binary blob carries no delimiter to
/// read and a compressed block carries no name value at all
/// (`crates/ferroan-scene/src/compressed_update.rs` 41), so neither is searched
/// here: a uuid in one is named by the field that carries it, or it does not
/// reach the digest.
fn mask_unnamed_uuids(blob: &mut Vec<u8>, tokens: &Tokens, own: Uuid) {
    let mut at = 0;
    while let Some(end) = uuid_run(blob, at) {
        let start = end - UNNAMED_UUID.len();
        // Past the run, so a run the mask has just written is not found again.
        at = end;
        let Some(id) = hex_uuid(&blob[start..end]) else {
            continue;
        };
        if tokens.uuids.contains_key(&id) {
            // An id the window has named keeps the token it publishes under.
            continue;
        }
        // An unnamed id that is this block's own object uuid is a different fact
        // from an unnamed id that is nothing's, and the two must not share one
        // value: see [`SELF_UUID`]. A nil `own` names no object and takes neither.
        let masked = if id == own && !own.is_nil() {
            SELF_UUID
        } else {
            UNNAMED_UUID
        };
        blob.splice(start..end, masked.as_bytes().iter().copied());
    }
}

/// The end of the first uuid-shaped run at or after `from`, one that neither a
/// hex digit nor a hyphen precedes or follows.
///
/// The bounding is what keeps a longer run of hex digits — an asset key, a
/// checksum, two ids written together — from being read as an id by way of the
/// thirty-six bytes inside it.
fn uuid_run(blob: &[u8], from: usize) -> Option<usize> {
    let mut at = from;
    while at + UNNAMED_UUID.len() <= blob.len() {
        let bounded = (at == 0 || !hex_or_hyphen(blob[at - 1]))
            && (at + UNNAMED_UUID.len() == blob.len()
                || !hex_or_hyphen(blob[at + UNNAMED_UUID.len()]));
        if bounded && hyphenated_uuid_at(blob, at) {
            return Some(at + UNNAMED_UUID.len());
        }
        at += 1;
    }
    None
}

fn hex_or_hyphen(byte: u8) -> bool {
    byte.is_ascii_hexdigit() || byte == b'-'
}

/// Is a uuid's hyphenated form spelled here — thirty-two hex digits in five
/// hyphen-separated runs of 8, 4, 4, 4 and 12?
fn hyphenated_uuid_at(blob: &[u8], at: usize) -> bool {
    let Some(run) = blob.get(at..at + UNNAMED_UUID.len()) else {
        return false;
    };
    run.iter().enumerate().all(|(at, byte)| match at {
        8 | 13 | 18 | 23 => *byte == b'-',
        _ => byte.is_ascii_hexdigit(),
    })
}

/// The uuid a run of thirty-six bytes spells.
///
/// The `uuid` dependency carries no parser, so the thirty-two hex digits are read
/// here rather than by `Uuid::parse_str`. A run [`hyphenated_uuid_at`] has
/// accepted always spells one; the `None` is for a caller that has not.
fn hex_uuid(run: &[u8]) -> Option<Uuid> {
    let mut digits = [0u8; 32];
    let mut at = 0;
    for (place, byte) in run.iter().enumerate() {
        if matches!(place, 8 | 13 | 18 | 23) {
            if *byte != b'-' {
                return None;
            }
            continue;
        }
        digits[at] = match byte {
            b'0'..=b'9' => byte - b'0',
            b'a'..=b'f' => byte - b'a' + 10,
            b'A'..=b'F' => byte - b'A' + 10,
            _ => return None,
        };
        at += 1;
    }
    if at != digits.len() {
        return None;
    }
    let mut bytes = [0u8; 16];
    for (place, digit) in digits.iter().enumerate() {
        bytes[place / 2] |= if place % 2 == 0 { *digit << 4 } else { *digit };
    }
    Uuid::from_slice(&bytes).ok()
}

/// The window's datagrams, as indices into the capture: the module's inbound
/// packets from the first one and everything the region sends behind them, up to
/// but not including the first `DeRezObject`. Retransmissions and datagrams that
/// do not parse are skipped, as they are in the walk.
///
/// The window opens at the first inbound attachment packet, so the arrival's
/// initial object data is not in it, and closes at the first `DeRezObject`
/// (291) behind the six, which is the scenario putting its objects away. What
/// follows that is cleanup rather than the module's business, and it is also
/// where the capture's tail — the part that depends on how long the run waits
/// before it logs out — would otherwise reach the comparison.
///
/// The naming pass and the publishing walk both read the window through this one
/// function, so neither can hold a window the other does not. A name handed out
/// from one and a body published from the other would be names of two different
/// windows, and the document would then record a run that never happened.
fn window(udp: &[Record]) -> Vec<usize> {
    let mut window = Vec::new();
    let mut started = false;
    for (at, record) in udp.iter().enumerate() {
        let Ok(packet) = parse_packet(&record.bytes) else {
            continue;
        };
        if packet.resent() {
            continue;
        }
        match record.kind {
            Kind::UdpIn if SENT.contains(&packet.id) => {
                started = true;
                window.push(at);
            }
            Kind::UdpIn if started && packet.id == CLEANUP => break,
            Kind::UdpOut if started && RECEIVED.contains(&packet.id) => window.push(at),
            _ => {}
        }
    }
    window
}

fn select(udp: &[Record]) -> Result<(Value, String), String> {
    for record in udp.iter().filter(|record| record.kind == Kind::UdpOut) {
        let Ok(packet) = parse_packet(&record.bytes) else {
            continue;
        };
        if FORBIDDEN.contains(&packet.id) {
            return Err(format!(
                "the run produced an object update {} packet, whose blocks this comparison does \
                 not decode; it is refused rather than read past",
                number(packet.id)
            ));
        }
    }
    let owner: Uuid = crate::live::ESTATE_OWNER
        .parse()
        .map_err(|_| "invalid harness owner".to_string())?;
    let mut walk = Walk {
        tokens: Tokens::default(),
        owner,
    };
    walk.avatar_locals(udp)?;
    // The naming pass first, so that every object the window holds is named
    // before any body is published and none of them is named by the order it
    // arrived in. The walk below then registers nothing the maps do not hold.
    let window = window(udp);
    walk.name(udp, &window)?;
    let mut sent = Vec::new();
    let mut sent_ids = Vec::new();
    // One list per received type, in capture order inside the type. The pin
    // schedules a 267 against a 16 within one step at a few milliseconds'
    // difference — two runs of this scenario at the pin put the same two
    // packets 15 ms apart in opposite orders — so where two types interleave is
    // not a fact about either server. The order inside one type is.
    let mut received: BTreeMap<u32, Vec<Value>> = BTreeMap::new();
    for at in &window {
        let record = &udp[*at];
        // The naming pass registers every id this walk registers, so the maps
        // cannot grow here and the count below is the one the pass left. This is
        // still the bound's fourth call site and not a dead check: [`Walk::name`]
        // asks it per surveyed datagram and not again after the sort hands out the
        // ids it held, so the maps can stand at the bound when the pass ends and
        // the sort's own registrations carry them one datagram's ids past it.
        // [`the_publishing_walk_refuses_past_the_token_bound`] drives that.
        walk.tokens.room(0)?;
        let Ok(packet) = parse_packet(&record.bytes) else {
            continue;
        };
        match record.kind {
            Kind::UdpIn if SENT.contains(&packet.id) => {
                sent.push(walk.sent(&packet, record)?.value());
                sent_ids.push(number(packet.id));
            }
            Kind::UdpOut if RECEIVED.contains(&packet.id) => {
                for published in walk.received(&packet, record)? {
                    received
                        .entry(published.r#type)
                        .or_default()
                        .push(published.value());
                }
            }
            _ => {}
        }
    }
    let expected = SENT.iter().map(|id| number(*id)).collect::<Vec<u32>>();
    if sent_ids != expected {
        return Err(format!(
            "the run sent {} of the module's six packets, {:?}, not the {:?} the scenario drives",
            sent_ids.len(),
            sent_ids,
            expected
        ));
    }
    let mut counts: BTreeMap<String, usize> = SENT
        .iter()
        .chain(RECEIVED.iter())
        .map(|id| (number(*id).to_string(), 0))
        .collect();
    for id in sent_ids.iter() {
        if let Some(hit) = counts.get_mut(&id.to_string()) {
            *hit += 1;
        }
    }
    let mut behind = 0;
    for (r#type, entries) in &received {
        behind += entries.len();
        if let Some(hit) = counts.get_mut(&r#type.to_string()) {
            *hit += entries.len();
        }
    }
    let document = json!({
        "sent": sent,
        "received": received,
        "counts": counts,
    });
    Ok((
        document,
        format!(
            "{} inbound packet(s) of the module's six and {} inbound entr{} behind them, an \
             object update publishing one per object block it carries",
            sent.len(),
            behind,
            if behind == 1 { "y" } else { "ies" },
        ),
    ))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use ferroan_capture::write_capture;
    use ferroan_protocol::Reader;
    use ferroan_protocol::build_packet;
    use ferroan_protocol::msgs::{
        agent_alert_message, clear_follow_cam_properties, de_rez_object,
        detach_attachment_into_inv, improved_terse_object_update, kill_object, object_attach,
        object_detach, object_drop, object_update, object_update_compressed, remove_inventory_item,
        rez_multiple_attachments_from_inv, rez_single_attachment_from_inv,
        update_create_inventory_item,
    };

    use super::*;

    /// The harness account. [`select`] reads it from `crate::live::ESTATE_OWNER`,
    /// so a synthetic run has to carry the same one for the aliasing to bite.
    fn owner() -> Uuid {
        Uuid::parse_str(crate::live::ESTATE_OWNER).expect("the harness owner parses")
    }

    /// One object a [`Placement`] places inside the window, with its own local id
    /// and its own part uuid so that it is an object nothing else has named.
    struct Placed {
        local: u32,
        uuid: Uuid,
    }

    /// Every id a synthetic run carries. Each varies with the seed, so two seeds
    /// are two runs of the same scenario and not one run written twice. None is
    /// nil except the group id: [`Tokens::uuid`] leaves a nil id alone, and a nil
    /// field would be the one place two runs could agree without being tokenised.
    struct Ids {
        owner: Uuid,
        session: Uuid,
        item: Uuid,
        second_item: Uuid,
        object: Uuid,
        second_object: Uuid,
        folder: Uuid,
        asset: Uuid,
        transaction: Uuid,
        sound: Uuid,
        compound: Uuid,
        local: u32,
        second_local: u32,
        parent: u32,
        avatar: u32,
        other: u32,
        /// The two objects [`Placement::LaterItem`] places inside the window.
        later: [Placed; 2],
        /// The two objects [`Placement::TiedInitial`] places inside the window.
        tied: [Placed; 2],
        /// The two otherwise identical objects [`Placement::ParentTransition`]
        /// places inside the window.
        parented: [Placed; 2],
        /// The worn root [`Placement::UnannouncedItem`] places inside the window.
        unnamed: Placed,
        /// The item uuid that root's name value carries and no packet in the
        /// window announces, so it is a uuid drawn per run and named by nothing.
        unannounced_item: Uuid,
        /// The two worn roots [`Placement::SelfReference`] places inside the
        /// window. The first one's name value carries its **own** part uuid and
        /// the second one's carries [`Ids::unannounced_item`], and nothing else
        /// about the two blocks differs: both are roots, both carry the same
        /// state, CRC, pcode, owner and sound.
        selfref: [Placed; 2],
        handle: u64,
        dilation: u16,
        crc: u32,
        inventory_crc: u32,
        creation: i32,
    }

    fn ids(seed: u128) -> Ids {
        let uuid = |salt: u128| Uuid::from_u128((salt << 120) | (seed << 64) | salt);
        Ids {
            owner: owner(),
            session: uuid(1),
            item: uuid(2),
            second_item: uuid(3),
            object: uuid(4),
            second_object: uuid(5),
            folder: uuid(6),
            asset: uuid(7),
            transaction: uuid(8),
            sound: uuid(9),
            compound: uuid(10),
            local: 0x4000_0000 | seed as u32,
            second_local: 0x4100_0000 | seed as u32,
            parent: 0x4200_0000 | seed as u32,
            avatar: 0x4300_0000 | seed as u32,
            // A local id no avatar block ever carried, so only the block's p_code
            // reads it as the avatar's.
            other: 0x4400_0000 | seed as u32,
            later: [
                Placed {
                    local: 0x4500_0000 | seed as u32,
                    uuid: uuid(0x45),
                },
                Placed {
                    local: 0x4600_0000 | seed as u32,
                    uuid: uuid(0x46),
                },
            ],
            tied: [
                Placed {
                    local: 0x4700_0000 | seed as u32,
                    uuid: uuid(0x47),
                },
                Placed {
                    local: 0x4800_0000 | seed as u32,
                    uuid: uuid(0x48),
                },
            ],
            parented: [
                Placed {
                    local: 0x4b00_0000 | seed as u32,
                    uuid: uuid(0x4b),
                },
                Placed {
                    local: 0x4c00_0000 | seed as u32,
                    uuid: uuid(0x4c),
                },
            ],
            unnamed: Placed {
                local: 0x4d00_0000 | seed as u32,
                uuid: uuid(0x4d),
            },
            // A salt no decoded field of the window carries, so the one uuid no
            // packet announces is this one.
            unannounced_item: uuid(0x4e),
            // The two salts do not follow their locals' prefixes the way the
            // groups above do: 0x4e is `unannounced_item`'s and the second root's
            // name value has to carry that one and not a uuid of its own, so the
            // pair moves clear of the 0x4x block rather than continue it.
            selfref: [
                Placed {
                    local: 0x5500_0000 | seed as u32,
                    uuid: uuid(0x55),
                },
                Placed {
                    local: 0x5700_0000 | seed as u32,
                    uuid: uuid(0x57),
                },
            ],
            handle: (1_u64 << 50) | seed as u64,
            dilation: u16::MAX - seed as u16,
            crc: 0x8000_0000 | seed as u32,
            inventory_crc: 0x4000_0000 | seed as u32,
            creation: 1_798_316_356_i32 ^ seed as i32,
        }
    }

    /// Where a run places objects the scenario itself does not put there, which
    /// is how the review's two constructions reach the comparator: a batcher may
    /// send a block of an object nothing has named at any point of the window,
    /// and both constructions are shapes of that.
    ///
    /// Every variant is a thing a run may do that the comparison is blind to by
    /// design, so every variant's two runs must produce one document.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
    enum Placement {
        /// The window as the pin sent it.
        #[default]
        Plain,
        /// Two objects the window has not named, between the reply to the first
        /// wear request and the detach that follows it. One carries the item that
        /// reply named and the other the item a later request names, so the
        /// second's `AttachItemID` is a uuid no decoded field has announced when
        /// the survey hashes the block.
        LaterItem,
        /// [`Placement::LaterItem`], with the first object's initial block sent a
        /// second time as a fresh datagram.
        LaterItemRepeated,
        /// Two objects the window has not named with the same initial state and
        /// distinct later states, so the two tie on their first masked block and
        /// the tie is broken by the second.
        TiedInitial,
        /// [`Placement::TiedInitial`], with the second object's initial block sent
        /// a second time as a fresh datagram — the shape three of the pin's own
        /// runs carried, recorded at `fixtures/attach/README.md`.
        TiedInitialRepeated,
        /// One worn root whose `AttachItemID` is a uuid no packet in the window
        /// announces, so the only place that uuid appears is the name value.
        UnannouncedItem,
        /// Two otherwise identical objects with the same parent, then an update
        /// clearing the second object's parent alone.
        ParentTransition,
        /// [`Placement::ParentTransition`], with the two initial blocks in the
        /// other order: each object's own sequence unchanged, and the two
        /// datagrams the batcher divided them over exchanged.
        ParentTransitionReversed,
        /// Two worn roots in one datagram, the nil parent and otherwise identical
        /// blocks, where the first's `AttachItemID` is the root's **own** part
        /// uuid and the second's is an inventory item no packet in the window
        /// announces. Those are the pin's two arms on `FromItemID`:
        /// `LLClientView.cs` 7685 writes `part.UUID` when it is zero and 7687
        /// writes `part.ParentGroup.FromItemID` when it is not, inside
        /// `IsAttachment` at 7680 and `IsRoot` at 7682. The naming pass registers
        /// an object's own uuid only after it has sorted, so at ranking time both
        /// uuids are unnamed and one mask value put the two roots on one digest.
        SelfReference,
        /// [`Placement::SelfReference`], with the two blocks in the other order.
        /// Each root keeps its own sequence and the two are one datagram either
        /// way, so the only thing the two runs differ in is which root the
        /// batcher sent first.
        SelfReferenceReversed,
    }

    /// What a test changes about a run. `point`, `lose`, `permission` and
    /// `mutate` are differences the comparison has to see; `resent`, `avatar`,
    /// `short`, `placement` and `divided` are things a run may do that it is
    /// blind to by design; and `divided` is the one it is blind to by ruling.
    #[derive(Clone, Copy)]
    struct Knobs {
        /// The attachment point of the 112, which the module decides.
        point: u8,
        /// Leave out one of the two blocks the 396 step rezzes.
        lose: bool,
        /// Clear one bit of the permission mask a 267 grants.
        permission: bool,
        /// Flip one bit of one state byte inside the 396 step's first block.
        mutate: bool,
        /// Retransmit a datagram the region already sent.
        resent: bool,
        /// Carry the avatar's own blocks inside the window.
        avatar: bool,
        /// Send only five of the module's six packets, as a run that died before
        /// the last step does.
        short: bool,
        /// Divide the 396 step's two blocks over two datagrams instead of the
        /// pin's one. This side rezzes one attachment per job ([D6]), the pin
        /// rezzes both inside one handler call, and the comparison reads objects
        /// rather than messages, so the two must produce one document.
        divided: bool,
        /// The objects the review's two constructions place inside the window.
        placement: Placement,
    }

    impl Default for Knobs {
        fn default() -> Self {
            Self {
                // `AttachmentPoint.LeftHand`, where the scenario wears the first
                // copy (`tools/bot/src/scenario/attach.rs`'s `LEFT_HAND`).
                point: 5,
                lose: false,
                permission: false,
                mutate: false,
                resent: false,
                avatar: false,
                short: false,
                divided: false,
                placement: Placement::Plain,
            }
        }
    }

    /// A synthetic capture, framed the way the harness frames one.
    struct Tape {
        records: Vec<Record>,
        sequence: u32,
        time: u64,
        acks: bool,
    }

    impl Tape {
        fn new(seed: u128) -> Tape {
            Tape {
                records: Vec::new(),
                sequence: 1,
                time: 1_000,
                // Even seeds carry an appended ack and odd ones do not: the header
                // bits a published datagram drops, so the two documents have to
                // agree whatever the run carried.
                acks: seed.is_multiple_of(2),
            }
        }

        fn add(&mut self, kind: Kind, message: &impl Msg, resent: bool) {
            let acks = if self.acks {
                vec![self.sequence]
            } else {
                Vec::new()
            };
            let mut bytes = Vec::new();
            // Q884, which the merge of 29 December brought in, made this answer
            // `Result<usize, SplitError>`: a variable block list past the count byte is
            // refused and `out` is left as it was, so an ignored Result here would push
            // a `Record` whose `bytes` are empty and have the comparator compare an
            // empty datagram instead of failing. The tape takes the refusal loudly, as
            // `xtask/src/twice.rs`'s own record builder does, and the message is one the
            // tape built itself and not one read from outside.
            build_packet(message, self.sequence, true, resent, &acks, &mut bytes).unwrap();
            self.records.push(Record {
                kind,
                time_ms: self.time,
                bytes,
            });
            self.sequence += 1;
            self.time += 13;
        }

        /// One datagram the bot sends and the region receives.
        fn send(&mut self, message: &impl Msg) {
            self.add(Kind::UdpIn, message, false);
        }

        /// One datagram the region sends and the bot receives.
        fn recv(&mut self, message: &impl Msg) {
            self.add(Kind::UdpOut, message, false);
        }

        /// The same datagram again, flagged as a retransmission.
        fn again(&mut self, message: &impl Msg) {
            self.add(Kind::UdpOut, message, true);
        }
    }

    /// One prim block, in the shape the pin's terse block has. The item uuid
    /// rides in `name_value` **as text**, which is why [`scan`] replaces every id
    /// in both its binary and its hyphenated form.
    fn prim(ids: &Ids, local: u32, full: Uuid, state: u8) -> object_update::ObjectData {
        prim_named(ids, local, full, state, ids.item)
    }

    /// One prim block naming an item other than [`Ids::item`], which is what the
    /// review's first construction needs: an object whose `AttachItemID` is a uuid
    /// a later request names.
    fn prim_named(
        ids: &Ids,
        local: u32,
        full: Uuid,
        state: u8,
        item: Uuid,
    ) -> object_update::ObjectData {
        let mut block = object_update::ObjectData {
            id: local,
            state,
            full_id: full,
            crc: ids.crc,
            p_code: 9,
            parent_id: ids.parent,
            owner_id: ids.owner,
            sound: ids.sound,
            ..Default::default()
        };
        block.name_value = format!("AttachItemID STRING RW SV {item}\0").into_bytes();
        block
    }

    fn update(ids: &Ids, blocks: Vec<object_update::ObjectData>) -> ObjectUpdate {
        ObjectUpdate {
            region_data: object_update::RegionData {
                region_handle: ids.handle,
                time_dilation: ids.dilation,
            },
            object_data: blocks,
            omitted_trailing_blocks: 0,
        }
    }

    fn clear_camera(object: Uuid) -> ClearFollowCamProperties {
        ClearFollowCamProperties {
            object_data: clear_follow_cam_properties::ObjectData { object_id: object },
        }
    }

    fn kill(local: u32) -> KillObject {
        KillObject {
            object_data: vec![kill_object::ObjectData { id: local }],
            omitted_trailing_blocks: 0,
        }
    }

    /// The inventory item a 267 tells the viewer about. `permission` clears one
    /// bit of the mask the region grants.
    fn granted(ids: &Ids, item: Uuid, name: &[u8], knobs: Knobs) -> UpdateCreateInventoryItem {
        let mut owner_mask = 0x01ff_ffff_u32;
        if knobs.permission {
            owner_mask &= !0x0000_0008;
        }
        UpdateCreateInventoryItem {
            agent_data: update_create_inventory_item::AgentData {
                agent_id: ids.owner,
                sim_approved: false,
                transaction_id: ids.transaction,
            },
            inventory_data: vec![update_create_inventory_item::InventoryData {
                item_id: item,
                folder_id: ids.folder,
                callback_id: 0,
                creator_id: ids.owner,
                owner_id: ids.owner,
                group_id: Uuid::nil(),
                base_mask: 0x01ff_ffff,
                owner_mask,
                group_mask: 0,
                everyone_mask: 0,
                next_owner_mask: 0,
                group_owned: false,
                asset_id: ids.asset,
                type_: 7,
                inv_type: 7,
                flags: 0,
                sale_type: 0,
                sale_price: 0,
                name: name.to_vec(),
                description: Vec::new(),
                creation_date: ids.creation,
                crc: ids.inventory_crc,
            }],
            omitted_trailing_blocks: 0,
        }
    }

    fn removed(ids: &Ids, item: Uuid) -> RemoveInventoryItem {
        RemoveInventoryItem {
            agent_data: remove_inventory_item::AgentData {
                agent_id: ids.owner,
                session_id: ids.session,
            },
            inventory_data: vec![remove_inventory_item::InventoryData { item_id: item }],
            omitted_trailing_blocks: 0,
        }
    }

    /// The window: the module's six outbound packets and the inbound ones behind
    /// them, in the order and the spacing the C# run at the pin sent them.
    fn window(tape: &mut Tape, knobs: Knobs, ids: &Ids) {
        if knobs.avatar {
            // The login's own avatar arrival, ahead of the first module packet.
            tape.recv(&update(
                ids,
                vec![object_update::ObjectData {
                    id: ids.avatar,
                    p_code: PCODE_AVATAR,
                    ..Default::default()
                }],
            ));
        }
        // 395: wear the first copy.
        tape.send(&RezSingleAttachmentFromInv {
            agent_data: rez_single_attachment_from_inv::AgentData {
                agent_id: ids.owner,
                session_id: ids.session,
            },
            object_data: rez_single_attachment_from_inv::ObjectData {
                item_id: ids.item,
                owner_id: ids.owner,
                attachment_pt: 5,
                item_flags: 0x20,
                group_mask: 0x01ff_ffff,
                everyone_mask: 0x01ff_ffff,
                next_owner_mask: 0,
                name: b"box one".to_vec(),
                description: Vec::new(),
            },
        });
        tape.recv(&update(ids, vec![prim(ids, ids.local, ids.object, 0x50)]));

        // The review's two constructions, placed where a batcher could place
        // them: inside the window, behind the reply to the first wear request and
        // ahead of the detach that follows it.
        match knobs.placement {
            Placement::Plain => {}
            Placement::LaterItem | Placement::LaterItemRepeated => {
                tape.recv(&update(
                    ids,
                    vec![
                        prim_named(ids, ids.later[0].local, ids.later[0].uuid, 0x50, ids.item),
                        prim_named(
                            ids,
                            ids.later[1].local,
                            ids.later[1].uuid,
                            0x50,
                            ids.second_item,
                        ),
                    ],
                ));
                if knobs.placement == Placement::LaterItemRepeated {
                    tape.recv(&update(
                        ids,
                        vec![prim_named(
                            ids,
                            ids.later[0].local,
                            ids.later[0].uuid,
                            0x50,
                            ids.item,
                        )],
                    ));
                }
            }
            Placement::TiedInitial | Placement::TiedInitialRepeated => {
                tape.recv(&update(
                    ids,
                    vec![
                        prim(ids, ids.tied[0].local, ids.tied[0].uuid, 0x50),
                        prim(ids, ids.tied[1].local, ids.tied[1].uuid, 0x50),
                    ],
                ));
                if knobs.placement == Placement::TiedInitialRepeated {
                    // The second object's initial block again, as a fresh
                    // datagram and not as a retransmission: the shape the pin's
                    // batcher left behind in three of the runs the fixture's
                    // README records.
                    tape.recv(&update(
                        ids,
                        vec![prim(ids, ids.tied[1].local, ids.tied[1].uuid, 0x50)],
                    ));
                }
                tape.recv(&update(
                    ids,
                    vec![
                        prim(ids, ids.tied[0].local, ids.tied[0].uuid, 0x60),
                        prim(ids, ids.tied[1].local, ids.tied[1].uuid, 0x03),
                    ],
                ));
            }
            Placement::UnannouncedItem => {
                // One worn root, a root because its parent is the nil id and for
                // no other reason: the finding is about the uuid its name value
                // holds and about nothing else in the block.
                let mut root = prim_named(
                    ids,
                    ids.unnamed.local,
                    ids.unnamed.uuid,
                    0x50,
                    ids.unannounced_item,
                );
                root.parent_id = 0;
                tape.recv(&update(ids, vec![root]));
            }
            Placement::ParentTransition | Placement::ParentTransitionReversed => {
                let first = prim(ids, ids.parented[0].local, ids.parented[0].uuid, 0x50);
                let second = prim(ids, ids.parented[1].local, ids.parented[1].uuid, 0x50);
                let mut blocks = vec![first, second];
                if knobs.placement == Placement::ParentTransitionReversed {
                    blocks.reverse();
                }
                tape.recv(&update(ids, blocks));
                // The second object's parent cleared and nothing else about it
                // changed. The pin writes the parent part's local id into the
                // block at `LLClientView.cs` 7731, so a cleared parent publishes
                // a different body and the comparison keeps it as a second entry.
                let mut cleared = prim(ids, ids.parented[1].local, ids.parented[1].uuid, 0x50);
                cleared.parent_id = 0;
                tape.recv(&update(ids, vec![cleared]));
            }
            Placement::SelfReference | Placement::SelfReferenceReversed => {
                // Two roots: the nil parent is what makes a block a root's and
                // nothing else about the two blocks differs. The first carries its
                // own part uuid in the name value, which is the
                // `FromItemID.IsZero()` arm at `LLClientView.cs` 7685; the second
                // carries an inventory item the window announces nowhere, which is
                // 7687's. One block each, so neither root has a repeat for the
                // comparison's rule to lower out.
                let mut first = prim_named(
                    ids,
                    ids.selfref[0].local,
                    ids.selfref[0].uuid,
                    0x50,
                    ids.selfref[0].uuid,
                );
                first.parent_id = 0;
                let mut second = prim_named(
                    ids,
                    ids.selfref[1].local,
                    ids.selfref[1].uuid,
                    0x50,
                    ids.unannounced_item,
                );
                second.parent_id = 0;
                let mut blocks = vec![first, second];
                if knobs.placement == Placement::SelfReferenceReversed {
                    blocks.reverse();
                }
                tape.recv(&update(ids, blocks));
            }
        }

        // 113: detach to the ground. The region clears the camera properties,
        // kills what came off and tells the viewer about the new inventory item.
        tape.send(&ObjectDetach {
            agent_data: object_detach::AgentData {
                agent_id: ids.owner,
                session_id: ids.session,
            },
            object_data: vec![object_detach::ObjectData {
                object_local_id: ids.local,
            }],
            omitted_trailing_blocks: 0,
        });
        tape.recv(&clear_camera(ids.object));
        tape.recv(&kill(ids.local));
        tape.recv(&kill(ids.second_local));
        tape.recv(&granted(ids, ids.item, b"box one", knobs));

        // 396: wear one and several from the inventory. The pin sends both
        // blocks in one datagram; `lose` leaves out the second, which is one
        // missing object.
        tape.send(&RezMultipleAttachmentsFromInv {
            agent_data: rez_multiple_attachments_from_inv::AgentData {
                agent_id: ids.owner,
                session_id: ids.session,
            },
            header_data: rez_multiple_attachments_from_inv::HeaderData {
                compound_msg_id: ids.compound,
                total_objects: 2,
                first_detach_all: false,
            },
            object_data: vec![
                rez_multiple_attachments_from_inv::ObjectData {
                    item_id: ids.item,
                    owner_id: ids.owner,
                    attachment_pt: 5,
                    item_flags: 0x20,
                    group_mask: 0x01ff_ffff,
                    everyone_mask: 0x01ff_ffff,
                    next_owner_mask: 0,
                    name: b"box one".to_vec(),
                    description: Vec::new(),
                },
                rez_multiple_attachments_from_inv::ObjectData {
                    item_id: ids.second_item,
                    owner_id: ids.owner,
                    attachment_pt: 1,
                    item_flags: 0x20,
                    group_mask: 0x01ff_ffff,
                    everyone_mask: 0x01ff_ffff,
                    next_owner_mask: 0,
                    name: b"box two".to_vec(),
                    description: Vec::new(),
                },
            ],
            omitted_trailing_blocks: 0,
        });
        let mut blocks = vec![
            prim(ids, ids.local, ids.object, 0x50),
            prim(ids, ids.second_local, ids.second_object, 0x50),
        ];
        if knobs.lose {
            blocks.pop();
        }
        if knobs.mutate
            && let Some(block) = blocks.first_mut()
        {
            block.state ^= 0x01;
        }
        if knobs.divided {
            // The pin's batcher put both blocks in one datagram; this side's rez
            // jobs are one attachment each, so the same two blocks arrive in two.
            // The blocks themselves are the same blocks in the same order, which
            // is what makes the two runs one document.
            for block in blocks {
                tape.recv(&update(ids, vec![block]));
            }
        } else {
            tape.recv(&update(ids, blocks));
        }

        // 397: detach to the inventory.
        tape.send(&DetachAttachmentIntoInv {
            object_data: detach_attachment_into_inv::ObjectData {
                agent_id: ids.owner,
                item_id: ids.second_item,
            },
        });
        tape.recv(&clear_camera(ids.second_object));
        tape.recv(&kill(ids.second_local));
        tape.recv(&granted(ids, ids.second_item, b"box two", knobs));
        tape.recv(&kill(ids.local));
        tape.recv(&update(ids, vec![prim(ids, ids.local, ids.object, 0x50)]));

        // 114: drop.
        tape.send(&ObjectDrop {
            agent_data: object_drop::AgentData {
                agent_id: ids.owner,
                session_id: ids.session,
            },
            object_data: vec![object_drop::ObjectData {
                object_local_id: ids.second_local,
            }],
            omitted_trailing_blocks: 0,
        });
        tape.recv(&clear_camera(ids.second_object));
        tape.recv(&removed(ids, ids.second_item));
        tape.recv(&update(
            ids,
            vec![prim(ids, ids.second_local, ids.second_object, 0x00)],
        ));

        // 112: wear one from the ground, at the point this comparison publishes.
        // A run that died before this step sends five, not six, and `select`
        // refuses it rather than comparing half a scenario.
        if !knobs.short {
            tape.send(&ObjectAttach {
                agent_data: object_attach::AgentData {
                    agent_id: ids.owner,
                    session_id: ids.session,
                    attachment_point: knobs.point,
                },
                object_data: vec![object_attach::ObjectData {
                    object_local_id: ids.local,
                    rotation: Default::default(),
                }],
                omitted_trailing_blocks: 0,
            });
            tape.recv(&granted(ids, ids.item, b"box one", knobs));
            tape.recv(&update(ids, vec![prim(ids, ids.local, ids.object, 0x60)]));
        }

        if knobs.resent {
            tape.again(&update(ids, vec![prim(ids, ids.local, ids.object, 0x50)]));
        }
        if knobs.avatar {
            // One block whose p_code says avatar and whose local id no earlier
            // block carried, and one carrying a registered avatar's local id
            // under a prim p_code. `Walk::avatar_locals` reads the first and the
            // window's one rule reads both, so a run carrying them produces the
            // document of a run carrying neither.
            tape.recv(&update(
                ids,
                vec![
                    object_update::ObjectData {
                        id: ids.other,
                        p_code: PCODE_AVATAR,
                        ..Default::default()
                    },
                    object_update::ObjectData {
                        id: ids.avatar,
                        p_code: 9,
                        ..Default::default()
                    },
                ],
            ));
            // The avatar's terse block, which carries no p_code at all: only the
            // id the packet above registered reads it as the avatar's. Its list
            // empties, so the packet goes with it and `counts["15"]` stays 0.
            tape.recv(&ImprovedTerseObjectUpdate {
                region_data: improved_terse_object_update::RegionData {
                    region_handle: ids.handle,
                    time_dilation: ids.dilation,
                },
                object_data: vec![improved_terse_object_update::ObjectData {
                    data: ids.avatar.to_le_bytes().to_vec(),
                    texture_entry: Vec::new(),
                }],
                omitted_trailing_blocks: 0,
            });
        }
    }

    /// The datagrams the scenario sends to put its objects away. The first one
    /// closes the window.
    fn cleanup(tape: &mut Tape, ids: &Ids) {
        for _ in 0..2 {
            tape.send(&DeRezObject {
                agent_data: de_rez_object::AgentData {
                    agent_id: ids.owner,
                    session_id: ids.session,
                },
                agent_block: de_rez_object::AgentBlock {
                    group_id: Uuid::nil(),
                    destination: 0,
                    destination_id: Uuid::nil(),
                    transaction_id: ids.transaction,
                    packet_count: 1,
                    packet_number: 0,
                },
                object_data: vec![de_rez_object::ObjectData {
                    object_local_id: ids.local,
                }],
                omitted_trailing_blocks: 0,
            });
        }
    }

    fn tape(knobs: Knobs, seed: u128) -> Vec<Record> {
        let ids = ids(seed);
        let mut tape = Tape::new(seed);
        window(&mut tape, knobs, &ids);
        cleanup(&mut tape, &ids);
        tape.records
    }

    /// A tape with `extra` spliced in inside the window, for the two packet
    /// types the C# recording at the pin never produced but the comparator reads.
    fn with_extra(seed: u128, extra: impl FnOnce(&mut Tape, &Ids)) -> Vec<Record> {
        let ids = ids(seed);
        let mut tape = Tape::new(seed);
        window(&mut tape, Knobs::default(), &ids);
        extra(&mut tape, &ids);
        cleanup(&mut tape, &ids);
        tape.records
    }

    fn document(knobs: Knobs, seed: u128) -> Value {
        select(&tape(knobs, seed))
            .expect("a synthetic run is one this comparator reads")
            .0
    }

    fn pretty(knobs: Knobs, seed: u128) -> String {
        serde_json::to_string_pretty(&document(knobs, seed)).expect("a document prints")
    }

    /// The document a tape wrote, as the window held it — repeats and all.
    fn held(records: &[Record]) -> Value {
        select(records)
            .expect("a synthetic run is one this comparator reads")
            .0
    }

    /// The same document as [`compared`] reads it.
    fn read(value: &Value) -> Value {
        compared(value).expect("a document this comparator wrote reads back")
    }

    /// One run's document as the comparison reads it and printed, which is the
    /// form two runs of one scenario have to agree in: [`compared`] leaves
    /// `counts` out, so a readout of traffic neither server decided does not read
    /// as a difference.
    fn read_of(knobs: Knobs, seed: u128) -> String {
        let records = tape(knobs, seed);
        serde_json::to_string_pretty(&read(&held(&records))).expect("a compared document prints")
    }

    /// The brief's green: a C# run against a second C# run. Every id, the region
    /// handle, the time dilation, the two CRCs, the creation date, the sequence
    /// numbers, the times and — on the even seed — the appended acks differ
    /// between the two tapes, and the document is one document.
    #[test]
    fn two_runs_of_the_scenario_produce_one_document() {
        assert_ne!(
            tape(Knobs::default(), 1),
            tape(Knobs::default(), 2),
            "the two synthetic runs are not the same bytes"
        );
        assert_eq!(
            pretty(Knobs::default(), 1),
            pretty(Knobs::default(), 2),
            "two runs of the same scenario must compare green"
        );
    }

    /// The brief's first red: one changed point.
    #[test]
    fn a_changed_attachment_point_is_a_difference() {
        let worn = pretty(Knobs::default(), 1);
        let moved = pretty(
            Knobs {
                point: 6,
                ..Knobs::default()
            },
            1,
        );
        assert_ne!(worn, moved);
        let where_ = first_difference(&worn, &moved);
        assert!(
            where_.contains("the first difference is at line"),
            "{where_}"
        );
    }

    /// The brief's second red: one missing object.
    #[test]
    fn a_missing_object_is_a_difference() {
        let both = pretty(Knobs::default(), 1);
        let one = pretty(
            Knobs {
                lose: true,
                ..Knobs::default()
            },
            1,
        );
        assert_ne!(both, one);
        let where_ = first_difference(&both, &one);
        assert!(
            where_.contains("the first difference is at line"),
            "{where_}"
        );
    }

    /// The brief's third red: one changed permission.
    #[test]
    fn a_changed_permission_is_a_difference() {
        let granted_all = pretty(Knobs::default(), 1);
        let refused = pretty(
            Knobs {
                permission: true,
                ..Knobs::default()
            },
            1,
        );
        assert_ne!(granted_all, refused);
        let where_ = first_difference(&granted_all, &refused);
        assert!(
            where_.contains("the first difference is at line"),
            "{where_}"
        );
    }

    /// The window closes at the first DeRezObject. What the scenario sends to put
    /// its objects away is cleanup, and the module packets behind it belong to the
    /// put away rather than to the run being compared. The sequence numbers of the
    /// second tape restart and nothing reads them.
    #[test]
    fn a_module_packet_behind_the_put_away_is_not_compared() {
        let ids = ids(1);
        let mut behind = Tape::new(1);
        behind.recv(&update(&ids, vec![prim(&ids, ids.local, ids.object, 0x50)]));
        let mut records = tape(Knobs::default(), 1);
        records.extend(behind.records);
        assert_eq!(
            select(&records).expect("a synthetic run reads").0,
            document(Knobs::default(), 1),
            "the packet behind the put away is cleanup, not the module"
        );
    }

    /// A run that died before its last step is not a run of the scenario, and is
    /// refused rather than compared: the put-away still happens after a failure
    /// in the middle, so the capture ends like a complete one and only the
    /// missing outbound packet gives it away.
    #[test]
    fn a_run_that_stopped_short_is_refused() {
        let error = select(&tape(
            Knobs {
                short: true,
                ..Knobs::default()
            },
            1,
        ))
        .expect_err("five of the module's six packets is not the scenario");
        assert!(
            error.contains("the run sent 5 of the module's six packets"),
            "{error}"
        );
        assert!(
            error.contains("not the [395, 113, 396, 397, 114, 112]"),
            "{error}"
        );
    }

    /// A retransmission is the same datagram twice on the wire, not a second
    /// packet of the module, so skipping it leaves the document alone.
    #[test]
    fn a_retransmitted_datagram_is_not_a_packet_of_the_module() {
        assert_ne!(
            tape(Knobs::default(), 1),
            tape(
                Knobs {
                    resent: true,
                    ..Knobs::default()
                },
                1
            ),
            "the tape carries the retransmission"
        );
        assert_eq!(
            pretty(Knobs::default(), 1),
            pretty(
                Knobs {
                    resent: true,
                    ..Knobs::default()
                },
                1
            ),
            "a retransmission is skipped, not compared"
        );
    }

    /// The avatar's own blocks are the viewer's business, not the module's, so a
    /// run carrying them produces the document of a run that does not. The knob
    /// carries three: a full block whose `PCode.Avatar` registers an id no
    /// earlier block carried, a full block carrying that registered id under a
    /// prim p_code, and a terse block carrying it, where no p_code reaches. All
    /// three go by the one rule, so a test that dropped it would go red on the
    /// first and the last and stay green on the middle.
    #[test]
    fn the_avatars_own_blocks_leave_no_trace() {
        assert_ne!(
            tape(Knobs::default(), 1),
            tape(
                Knobs {
                    avatar: true,
                    ..Knobs::default()
                },
                1
            ),
            "the tape carries the avatar's blocks"
        );
        assert_eq!(
            pretty(Knobs::default(), 1),
            pretty(
                Knobs {
                    avatar: true,
                    ..Knobs::default()
                },
                1
            ),
            "the avatar's own blocks are left out"
        );
    }

    /// A run that produced one of the types this comparator does not decode is
    /// refused rather than compared without it, and the refusal names the packet.
    /// `ObjectUpdateCached` (14) is `{ID U32}{CRC U32}{UpdateFlags U32}` and
    /// carries no block to name an object by; `ObjectUpdateCompressed` (13) does
    /// and is read, which the test below witnesses.
    #[test]
    fn a_cached_object_update_is_refused() {
        let records = with_extra(1, |tape, _| {
            tape.recv(&ObjectUpdateCached::default());
        });
        let error = select(&records).expect_err("a 14 is refused, not compared");
        assert!(
            error.contains(&format!(
                "object update {} packet",
                number(ObjectUpdateCached::ID)
            )),
            "{error}"
        );
        // The same tape without one reads, so the refusal is about the packet
        // and not about the tape.
        assert!(select(&tape(Knobs::default(), 1)).is_ok());
    }

    /// One `ObjectUpdateCompressed` datagram carrying the block a C# run captured
    /// into `fixtures/prim-compressed`. The block's bytes are that capture's and
    /// are not written here; only the message around it — the region data and the
    /// block count — belongs to this test, and the layout the comparator reads is
    /// the pin's own: `CreateCompressedUpdateBlockZC` writes the part uuid and
    /// then the local id into the data ahead of every other field
    /// (`LLClientView.cs` 8167–8168 for trees and grass and 8329–8330 for the
    /// general branch, at Pin10 `7dbaf74dd6`).
    fn compressed(ids: &Ids) -> ObjectUpdateCompressed {
        let bytes = fs::read(crate::repo_root().join("fixtures/prim-compressed/part-3.bin"))
            .expect("the captured compressed block reads");
        let mut reader = Reader::new(&bytes);
        let block = object_update_compressed::ObjectData::decode(&mut reader)
            .expect("the captured block decodes as the pin wrote it");
        assert_eq!(
            reader.remaining(),
            0,
            "the fixture file is exactly one block, so the test reads a whole one"
        );
        ObjectUpdateCompressed {
            region_data: object_update_compressed::RegionData {
                region_handle: ids.handle,
                time_dilation: ids.dilation,
            },
            object_data: vec![block],
            omitted_trailing_blocks: 0,
        }
    }

    /// The captured mesh child at `fixtures/prim-compressed/part-2.bin`: a block
    /// the pin's general branch wrote under `CompressedFlags.HasParent`, 227 bytes
    /// of data whose flags at 64 are `0x20` and whose parent at 84 is the local id
    /// of the group it belongs to. `xtask/src/prim_compressed.rs` holds that
    /// fixture set; this comparator's own recording holds no `13` at all, so the
    /// witness for a compressed parent is a captured block and not a run of this
    /// scenario.
    ///
    /// The captured parent is overwritten with `ids.parent`, so two seeds carry
    /// the parent each one's own scenario used. That is what two real runs carry
    /// and what the block's own constant cannot show: on a constant `1` the two
    /// runs agree whether or not the comparator maps the field, which is exactly
    /// the control the review of 28 December at 13:45 ran first.
    fn mesh_child(ids: &Ids) -> ObjectUpdateCompressed {
        let bytes = fs::read(crate::repo_root().join("fixtures/prim-compressed/part-2.bin"))
            .expect("the captured mesh child reads");
        let mut reader = Reader::new(&bytes);
        let mut block = object_update_compressed::ObjectData::decode(&mut reader)
            .expect("the captured block decodes as the pin wrote it");
        assert_eq!(
            reader.remaining(),
            0,
            "the fixture file is exactly one block, so the test reads a whole one"
        );
        let at = compressed_parent(&block.data)
            .expect("the captured block's flags say where its parent sits")
            .expect("and it carries one");
        assert_eq!(
            at, COMPRESSED_PARENT_AT,
            "the captured block carries no angular velocity, so the parent sits where the flag \
             test puts it"
        );
        block.data[at..at + 4].copy_from_slice(&ids.parent.to_le_bytes());
        ObjectUpdateCompressed {
            region_data: object_update_compressed::RegionData {
                region_handle: ids.handle,
                time_dilation: ids.dilation,
            },
            object_data: vec![block],
            omitted_trailing_blocks: 0,
        }
    }

    /// The captured spinning child at `fixtures/prim-compressed/part-9.bin` as the
    /// pin wrote it, unmodified. It is the one block in that fixture set whose
    /// flags carry `HasAngularVelocity` beside `HasParent` — `0xa0` at 64 — so the
    /// pin wrote its twelve-byte vector between the owner and the parent
    /// (`LLClientView.cs` 8349–8351 at Pin10 `7dbaf74dd6`) and the parent sits
    /// twelve bytes later than [`COMPRESSED_PARENT_AT`] says. The block [`mesh_child`]
    /// holds carries `HasParent` alone, and the fixture's own README records this
    /// one's captured vector as (0, 0, 0.25) and its parent as the box root's local
    /// id.
    fn spinning_child_block() -> object_update_compressed::ObjectData {
        let bytes = fs::read(crate::repo_root().join("fixtures/prim-compressed/part-9.bin"))
            .expect("the captured spinning child reads");
        let mut reader = Reader::new(&bytes);
        let block = object_update_compressed::ObjectData::decode(&mut reader)
            .expect("the captured block decodes as the pin wrote it");
        assert_eq!(
            reader.remaining(),
            0,
            "the fixture file is exactly one block, so the test reads a whole one"
        );
        block
    }

    /// The same captured block in a datagram, with the parent the run carries
    /// standing where the captured one stood. As in [`mesh_child`], a constant the
    /// two runs already agree on cannot show whether the field was mapped.
    fn spinning_child(ids: &Ids) -> ObjectUpdateCompressed {
        let mut block = spinning_child_block();
        let at = compressed_parent(&block.data)
            .expect("the captured block's flags say where its parent sits")
            .expect("and it carries one");
        assert_eq!(
            at,
            COMPRESSED_PARENT_AT + COMPRESSED_ANGULAR_VELOCITY,
            "the angular velocity the pin writes ahead of the parent moves it twelve bytes later"
        );
        block.data[at..at + 4].copy_from_slice(&ids.parent.to_le_bytes());
        ObjectUpdateCompressed {
            region_data: object_update_compressed::RegionData {
                region_handle: ids.handle,
                time_dilation: ids.dilation,
            },
            object_data: vec![block],
            omitted_trailing_blocks: 0,
        }
    }

    /// A run that produced a `13` is read and not refused, and its block is
    /// published one entry per block named by the object it belongs to — the thing
    /// the module doc used to say a compressed block could not do.
    ///
    /// No measured run of this scenario produced one, so the run here is
    /// synthetic and the block inside it is a captured C# one. What the entry
    /// publishes is read back out of the body the comparator wrote.
    #[test]
    fn a_compressed_object_update_is_published_per_block() {
        let records = with_extra(1, |tape, ids| {
            tape.recv(&compressed(ids));
        });
        let group = number(ObjectUpdateCompressed::ID).to_string();
        let document = held(&records);
        let entries = document["received"][group.as_str()]
            .as_array()
            .expect("the run's compressed group is a list");
        assert_eq!(entries.len(), 1, "one block, one entry");
        assert!(
            entries[0]["object"].is_number(),
            "the entry names the object its block belongs to: {entries:?}"
        );
        // A second run of the same scenario carries different ids, and the entry
        // is the same one: the ids left with the run and the object kept its name.
        let other = with_extra(2, |tape, ids| {
            tape.recv(&compressed(ids));
        });
        let other = held(&other);
        assert_eq!(
            other["received"][group.as_str()]
                .as_array()
                .expect("a list"),
            entries,
            "a second run publishes the same entry"
        );

        // What the entry publishes, read back out of the body.
        let record = records
            .iter()
            .find(|record| {
                record.kind == Kind::UdpOut
                    && parse_packet(&record.bytes)
                        .is_ok_and(|packet| packet.id == ObjectUpdateCompressed::ID)
            })
            .expect("the run carried the compressed datagram");
        let packet = parse_packet(&record.bytes).expect("it parses");
        let mut walk = Walk {
            tokens: Tokens::default(),
            owner: owner(),
        };
        walk.avatar_locals(&records)
            .expect("the walk reads the capture");
        let published = walk
            .received(&packet, record)
            .expect("a compressed update is read");
        assert_eq!(published.len(), 1, "one block, one entry");
        let republished =
            ObjectUpdateCompressed::decode(&published[0].body).expect("the published body decodes");
        assert_eq!(
            republished.region_data.region_handle, 0,
            "the region handle left, as it does in a full block"
        );
        assert_eq!(
            republished.region_data.time_dilation,
            u16::MAX,
            "and so did the dilation"
        );
        assert_eq!(
            republished.omitted_trailing_blocks, 0,
            "the count describes the datagram the sender wrote, not this one block"
        );
        assert_eq!(
            republished.object_data.len(),
            1,
            "the entry carries one block"
        );
        let captured = compressed(&ids(1)).object_data;
        assert_eq!(
            captured.len(),
            1,
            "the captured run carries the same one block"
        );
        let captured = &captured[0].data;
        let published_block = &republished.object_data[0].data;
        assert!(
            published_block.len() >= COMPRESSED_HEAD && captured.len() >= COMPRESSED_HEAD,
            "both blocks carry the head the pin writes"
        );
        assert_ne!(
            &published_block[..COMPRESSED_LOCAL_AT],
            &captured[..COMPRESSED_LOCAL_AT],
            "the part uuid left with the ids"
        );
        assert_ne!(
            published_block[COMPRESSED_LOCAL_AT..COMPRESSED_LOCAL_AT + 4],
            captured[COMPRESSED_LOCAL_AT..COMPRESSED_LOCAL_AT + 4],
            "and so did the local id"
        );
        assert_eq!(
            &published_block[COMPRESSED_CRC_AT..COMPRESSED_HEAD],
            &[0, 0, 0, 0],
            "the PseudoCRC left, as a full block's crc does"
        );
        assert_eq!(
            published_block[20..COMPRESSED_CRC_AT],
            captured[20..COMPRESSED_CRC_AT],
            "and the pcode and the state did not: they are the object, not a time"
        );
    }

    /// A compressed block names the parent it belongs to by the same token a full
    /// block's `parent_id` gets, so two runs whose parents are their own
    /// scenarios' publish one entry.
    ///
    /// This is the review's own experiment of 28 December at 13:45, which compared
    /// two runs on the captured mesh child: the control with identical parent bytes
    /// passed and the child given each run's corresponding parent local id failed.
    /// What failed was the body, because the parent's four bytes are payload the
    /// comparator hashed as they stood, and [`object_order`] cannot reach inside a
    /// digest to regroup what it covers.
    #[test]
    fn a_compressed_block_names_its_parent_by_the_token_a_full_block_uses() {
        let group = number(ObjectUpdateCompressed::ID).to_string();
        let run = |seed: u128| {
            let records = with_extra(seed, |tape, ids| {
                tape.recv(&mesh_child(ids));
            });
            (
                held(&records)["received"][group.clone()]
                    .as_array()
                    .expect("the run's compressed group is a list")
                    .clone(),
                records,
            )
        };
        let (first, records) = run(1);
        let (second, _) = run(2);
        assert_eq!(
            first, second,
            "two runs whose parents are their own scenarios' publish one entry, and the parent \
             the run carried is not in it"
        );

        // The same reading, taken apart: the entry names the parent by a token and
        // not by the id the run carried.
        let record = records
            .iter()
            .find(|record| {
                record.kind == Kind::UdpOut
                    && parse_packet(&record.bytes)
                        .is_ok_and(|packet| packet.id == ObjectUpdateCompressed::ID)
            })
            .expect("the run carried the compressed datagram");
        let packet = parse_packet(&record.bytes).expect("it parses");
        let mut walk = Walk {
            tokens: Tokens::default(),
            owner: owner(),
        };
        walk.avatar_locals(&records)
            .expect("the walk reads the capture");
        let published = walk
            .received(&packet, record)
            .expect("a compressed update is read");
        assert_eq!(published.len(), 1, "one block, one entry");
        let republished =
            ObjectUpdateCompressed::decode(&published[0].body).expect("the published body decodes");
        let block = &republished.object_data[0].data;
        let at = compressed_parent(block)
            .expect("the published block still says it carries a parent")
            .expect("and still does");
        let parent = u32::from_le_bytes([block[at], block[at + 1], block[at + 2], block[at + 3]]);
        assert_ne!(
            parent,
            ids(1).parent,
            "the run's own parent left with the ids"
        );
        assert!(
            (LOCAL_BASE..LOCAL_BASE + u32::try_from(MAX_TOKENS).expect("the bound fits a u32"))
                .contains(&parent),
            "and the entry names it by the token the local map gives: {parent:#010x}"
        );
    }

    /// A block whose flags promise a parent it does not reach is refused by name
    /// and not read past. The flags come out of the capture, so a capture can carry
    /// `HasParent` on a block too short to hold the field, and the walk refuses it
    /// rather than indexing past the end of a buffer a run sized.
    #[test]
    fn a_compressed_block_whose_flags_promise_a_parent_it_does_not_reach_is_refused() {
        let mut block = mesh_child(&ids(1))
            .object_data
            .into_iter()
            .next()
            .expect("the captured mesh child carries one block");
        block.data.truncate(COMPRESSED_PARENT_AT);
        let error = compressed_parent(&block.data)
            .expect_err("the flags promise a field the block does not reach");
        assert!(
            error.contains("does not reach"),
            "the refusal names the block's own length: {error}"
        );

        // The same block the way a capture reaches it, through the walk.
        let records = with_extra(1, |tape, ids| {
            tape.recv(&ObjectUpdateCompressed {
                region_data: object_update_compressed::RegionData {
                    region_handle: ids.handle,
                    time_dilation: ids.dilation,
                },
                object_data: vec![block],
                omitted_trailing_blocks: 0,
            });
        });
        let error = select(&records).expect_err("the walk refuses the block");
        assert!(
            error.contains("does not reach"),
            "and the refusal is the run's own error, not a panic: {error}"
        );
    }

    /// The twelve bytes the pin writes between the owner and the parent for a
    /// block whose flags carry `HasAngularVelocity` move the parent field, and the
    /// captured spinning child is the block in the fixture set that carries them.
    /// Read at [`COMPRESSED_PARENT_AT`] the same block answers the first word of
    /// that vector and not a parent, so the shift is not an arithmetic detail of
    /// the offset: it decides which four bytes of a capture are published as the
    /// parent, and the test below reads the capture rather than a document this
    /// module assembled.
    #[test]
    fn a_compressed_block_with_angular_velocity_names_its_parent_twelve_bytes_later() {
        let group = number(ObjectUpdateCompressed::ID).to_string();
        let records = with_extra(1, |tape, ids| {
            tape.recv(&spinning_child(ids));
        });
        let document = held(&records);
        let rows = document["received"][group.as_str()]
            .as_array()
            .expect("the run publishes the block under the compressed type");
        assert_eq!(rows.len(), 1, "one block, one entry");

        let record = records
            .iter()
            .find(|record| {
                record.kind == Kind::UdpOut
                    && parse_packet(&record.bytes)
                        .is_ok_and(|packet| packet.id == ObjectUpdateCompressed::ID)
            })
            .expect("the run carried the compressed datagram");
        let packet = parse_packet(&record.bytes).expect("it parses");
        let mut walk = Walk {
            tokens: Tokens::default(),
            owner: owner(),
        };
        walk.avatar_locals(&records)
            .expect("the walk reads the capture");
        let published = walk
            .received(&packet, record)
            .expect("a compressed update is read");
        assert_eq!(published.len(), 1, "one block, one entry");
        let republished =
            ObjectUpdateCompressed::decode(&published[0].body).expect("the published body decodes");
        let block = &republished.object_data[0].data;
        let at = compressed_parent(block)
            .expect("the published block still says it carries a parent")
            .expect("and still does");
        assert_eq!(
            at,
            COMPRESSED_PARENT_AT + COMPRESSED_ANGULAR_VELOCITY,
            "and the walk read it at the offset the flags give, not at the one a block carrying \
             no angular velocity would answer"
        );
        let parent = u32::from_le_bytes([block[at], block[at + 1], block[at + 2], block[at + 3]]);
        assert_ne!(
            parent,
            ids(1).parent,
            "the run's own parent left with the ids"
        );
        assert!(
            (LOCAL_BASE..LOCAL_BASE + u32::try_from(MAX_TOKENS).expect("the bound fits a u32"))
                .contains(&parent),
            "and the entry names it by the token the local map gives: {parent:#010x}"
        );

        // The vector ahead of the parent is the capture's own and not the parent:
        // the walk wrote four bytes at `at` and left the twelve before it standing.
        let captured = spinning_child_block();
        assert_eq!(
            block[COMPRESSED_PARENT_AT..at],
            captured.data[COMPRESSED_PARENT_AT..at],
            "the angular velocity the capture carried stands where the capture put it"
        );
    }

    /// A block whose flags promise a parent twelve bytes past the end one carrying
    /// no angular velocity would need is refused at the offset the flags name. The
    /// captured spinning child cut to [`COMPRESSED_PARENT_AT`] plus six bytes is
    /// long enough for the unshifted read and short for this one, so a comparator
    /// that read the parent without the shift would publish it here rather than
    /// refuse it — and the four bytes it published would be the first word of the
    /// block's angular velocity.
    #[test]
    fn a_compressed_block_whose_parent_sits_twelve_bytes_past_its_end_is_refused() {
        let mut block = spinning_child_block();
        block.data.truncate(COMPRESSED_PARENT_AT + 6);
        let shifted = COMPRESSED_PARENT_AT + COMPRESSED_ANGULAR_VELOCITY;
        let error = compressed_parent(&block.data)
            .expect_err("the flags promise a field the block does not reach");
        assert!(
            error.contains(&format!("sits at {shifted}")),
            "the refusal names the offset the flags give and not the unshifted one: {error}"
        );

        // The same block the way a capture reaches it, through the walk.
        let records = with_extra(1, |tape, ids| {
            tape.recv(&ObjectUpdateCompressed {
                region_data: object_update_compressed::RegionData {
                    region_handle: ids.handle,
                    time_dilation: ids.dilation,
                },
                object_data: vec![block],
                omitted_trailing_blocks: 0,
            });
        });
        let error = select(&records).expect_err("the walk refuses the block");
        assert!(
            error.contains("does not reach"),
            "and the refusal is the run's own error, not a panic: {error}"
        );
    }

    /// The order across objects is a fact about the run and not about either
    /// server, and the order inside one object is a fact about the object. The
    /// review of this row swapped the adjacent blocks of two objects in the
    /// committed fixture — every block keeping its bytes and each object keeping
    /// its own sequence — and the comparison went red. It reads green now, and a
    /// reorder of two blocks of one object still reads red.
    ///
    /// The fixture is the witness: it is what one C# run at the pin wrote, so
    /// both sides start from captured bytes and not from a document this test
    /// assembled.
    #[test]
    fn the_order_across_objects_is_not_a_difference_and_within_one_is() {
        let stored = fs::read_to_string(fixture_dir().join(FILE)).expect("the fixture reads");
        let fixture: Value = serde_json::from_str(&stored).expect("the fixture is a document");
        let group = number(ObjectUpdate::ID).to_string();
        let entries = fixture["received"][group.as_str()]
            .as_array()
            .expect("the fixture's object update group is a list")
            .clone();

        // Which entry is the first of its bytes in the list, and which is the only
        // one with those bytes. The discount drops a repeat, so a pair one of
        // whose entries is a repeat can change place without changing what the
        // comparison reads, and a test built on that pair would pass with or
        // without the regrouping.
        let mut seen: Vec<&Value> = Vec::new();
        let firsts: Vec<bool> = entries
            .iter()
            .map(|entry| {
                let fresh = !seen.contains(&entry);
                seen.push(entry);
                fresh
            })
            .collect();
        let alone: Vec<bool> = entries
            .iter()
            .enumerate()
            .map(|(at, entry)| {
                entries
                    .iter()
                    .enumerate()
                    .all(|(other, value)| other == at || value != entry)
            })
            .collect();
        let named = |index: usize| entries[index]["object"].is_number();

        let across = entries
            .windows(2)
            .enumerate()
            .position(|(at, pair)| {
                named(at) && pair[0]["object"] != pair[1]["object"] && firsts[at] && firsts[at + 1]
            })
            .expect("the fixture carries two objects' blocks next to each other");
        let mut swapped = fixture.clone();
        swapped["received"][group.as_str()]
            .as_array_mut()
            .expect("a list")
            .swap(across, across + 1);
        assert_ne!(
            swapped["received"][group.as_str()],
            fixture["received"][group.as_str()],
            "the reorder is real: the run's own list changed place"
        );
        assert_eq!(
            compared(&swapped).expect("the swapped fixture reads"),
            compared(&fixture).expect("the fixture reads"),
            "swapping two objects' blocks is not a difference: which datagram carried \
             them is a fact about the run and not about either server"
        );

        let within = entries
            .windows(2)
            .enumerate()
            .position(|(at, pair)| {
                named(at)
                    && pair[0]["object"] == pair[1]["object"]
                    && pair[0] != pair[1]
                    && alone[at]
                    && alone[at + 1]
            })
            .expect(
                "the fixture carries two different blocks of one object next to \
                     each other",
            );
        let mut reversed = fixture.clone();
        reversed["received"][group.as_str()]
            .as_array_mut()
            .expect("a list")
            .swap(within, within + 1);
        assert_ne!(
            compared(&reversed).expect("the reordered fixture reads"),
            compared(&fixture).expect("the fixture reads"),
            "reversing two blocks of one object is a difference: that order is a fact \
             about the object"
        );
    }

    /// Two objects neither the `sent` list nor an earlier entry has named are
    /// ordered by what they carry and not by the order the window reached them
    /// in. This is the review's own case: it reversed the two previously unseen
    /// objects of one `12`, keeping each block intact and each object's own
    /// sequence unchanged, and the comparison reddened on a run that had sent
    /// every byte of both.
    ///
    /// Asked of both divisions — one `12` carrying both blocks and two carrying
    /// one each — because the pin divides the same objects over its messages
    /// differently from run to run and the ruling asks for the case in both.
    #[test]
    fn two_objects_the_window_has_not_named_are_ordered_by_content_not_arrival() {
        const SEED: u128 = 1;
        let ids = ids(SEED);
        let first = (
            0x4500_0000u32 | SEED as u32,
            Uuid::from_u128((0x45u128 << 120) | (SEED << 64)),
        );
        let second = (
            0x4600_0000u32 | SEED as u32,
            Uuid::from_u128((0x46u128 << 120) | (SEED << 64)),
        );
        let build = |reversed: bool, divided: bool| {
            let mut blocks = vec![
                prim(&ids, first.0, first.1, 0x50),
                prim(&ids, second.0, second.1, 0x60),
            ];
            if reversed {
                blocks.reverse();
            }
            let mut tape = Tape::new(SEED);
            window(&mut tape, Knobs::default(), &ids);
            if divided {
                for block in blocks {
                    tape.recv(&update(&ids, vec![block]));
                }
            } else {
                tape.recv(&update(&ids, blocks));
            }
            cleanup(&mut tape, &ids);
            read(&held(&tape.records))
        };
        let group = number(ObjectUpdate::ID).to_string();
        let published = |view: &Value| -> Vec<(u64, String)> {
            view["received"][group.as_str()]
                .as_array()
                .expect("the object update group is a list")
                .iter()
                .rev()
                .take(2)
                .map(|entry| {
                    (
                        entry["object"]
                            .as_u64()
                            .expect("an object update entry names its object"),
                        entry["sha256"]
                            .as_str()
                            .expect("a block past the literal bound is a digest")
                            .to_string(),
                    )
                })
                .collect()
        };

        let forward = published(&build(false, false));
        assert_eq!(forward.len(), 2, "both objects are published");
        assert_ne!(
            forward[0].0, forward[1].0,
            "each object is published under a name of its own"
        );
        assert_ne!(
            forward[0].1, forward[1].1,
            "and under content of its own, so the pair below can tell them apart"
        );
        assert_eq!(
            forward,
            published(&build(true, false)),
            "reversing which of two unseen objects arrives first is not a difference: \
             the naming pass orders them by what they carry"
        );
        assert_eq!(
            published(&build(false, true)),
            published(&build(true, true)),
            "the same reversal divided over two `12` messages is not a difference either"
        );
    }

    /// The seeds both review constructions sweep. The review ran twenty-three and
    /// recorded all twenty-three comparing green once the ranking input carried no
    /// uuid the window had not named; the same twenty-three are kept here so the
    /// sweep this repository holds is the sweep the review ran.
    const SEEDS: u128 = 23;

    /// An item a later request names does not move an object's name.
    ///
    /// The review's first construction, over every seed and with one object's
    /// initial block sent again: two objects the window has not named, placed
    /// between the reply to the first wear request and the detach that follows it,
    /// one carrying the item that reply named and the other the item the `396`
    /// ahead of them names. The second's `AttachItemID` is therefore a uuid no
    /// decoded field has announced when the survey hashes its block, and a digest
    /// carrying the raw bytes of that uuid carries bytes drawn per run: the two
    /// objects sorted to different names and the two runs compared red on the same
    /// object states in the same arrival order.
    #[test]
    fn an_item_a_later_request_names_does_not_move_an_objects_name() {
        for placement in [Placement::LaterItem, Placement::LaterItemRepeated] {
            let knobs = Knobs {
                placement,
                ..Knobs::default()
            };
            let first = read_of(knobs, 1);
            for seed in 1..=SEEDS {
                assert_eq!(
                    read_of(knobs, seed),
                    first,
                    "seed {seed} under {placement:?}: two runs of one scenario must compare \
                     green however an item's uuid was drawn"
                );
            }
        }
    }

    /// An exact repeat does not reverse the names two objects are given.
    ///
    /// The review's second construction, over every seed: two objects the window
    /// has not named with the same initial state and distinct later states, so
    /// their first masked blocks tie and the second of them decides which object
    /// is named which. Sending the second object's initial block again as a fresh
    /// datagram puts a third digest into the sequence the tie is broken by, while
    /// the comparison's own exact-repeat rule drops that same block from the
    /// document at [`compared`] — a rule the names were fixed before it ran. The
    /// two runs therefore compared red on a repeat the comparison is blind to.
    #[test]
    fn an_exact_repeat_does_not_reverse_the_names_two_objects_are_given() {
        let plain = Knobs {
            placement: Placement::TiedInitial,
            ..Knobs::default()
        };
        let repeated = Knobs {
            placement: Placement::TiedInitialRepeated,
            ..Knobs::default()
        };
        // The repeat is a block the comparison drops, so the two tapes are not the
        // same bytes and the two documents are not the same before it runs.
        assert_ne!(
            tape(plain, SEEDS),
            tape(repeated, SEEDS),
            "the two synthetic runs are not the same bytes"
        );
        for seed in 1..=SEEDS {
            assert_eq!(
                read_of(plain, seed),
                read_of(repeated, seed),
                "seed {seed}: a repeat the comparison drops must not move a name"
            );
        }
    }

    /// An item no packet announces is masked in the published body as it is in
    /// the ranking's.
    ///
    /// The review's construction of 29 December at 08:27: one worn root whose
    /// `AttachItemID` is a uuid the window names nowhere, so the only place that
    /// uuid appears is the name value the pin writes it into at
    /// `LLClientView.cs` 7687. [`masked_block`] runs [`mask_unnamed_uuids`] over
    /// the name value before it digests, and the publishing walk re-read the
    /// original block and substituted only the ids the maps hold, so the uuid
    /// each run drew reached its own body: seeds 1 and 18 compared red on one
    /// worn root. Publication now masks what the ranking masks and keeps the
    /// token where an id has one.
    ///
    /// Two witnesses, because the sweep alone stays green on a construction that
    /// placed nothing: the sweep over every seed, and the body read back out of
    /// the published entry carrying [`UNNAMED_UUID`] and not the uuid the run
    /// drew.
    #[test]
    fn an_item_no_packet_announces_is_masked_in_the_published_body_too() {
        let knobs = Knobs {
            placement: Placement::UnannouncedItem,
            ..Knobs::default()
        };
        let first = read_of(knobs, 1);
        for seed in 1..=SEEDS {
            assert_eq!(
                read_of(knobs, seed),
                first,
                "seed {seed}: an item uuid no packet announces is drawn per run, so a body \
                 carrying it raw is a body no second run shares"
            );
        }

        // The construction is live, and the mask is what closes it. The window
        // announces no such uuid, and the entry the publishing walk writes for
        // the root carries the masked one.
        let ids = ids(1);
        let records = tape(knobs, 1);
        let mut walk = Walk {
            tokens: Tokens::default(),
            owner: owner(),
        };
        walk.avatar_locals(&records)
            .expect("the walk reads the capture");
        walk.announce(&records, &super::window(&records))
            .expect("the first sweep reads the capture");
        assert!(
            !walk.tokens.uuids.contains_key(&ids.unannounced_item),
            "the window names the item, so this is not the construction the finding is about"
        );
        let found = records
            .iter()
            .filter(|record| record.kind == Kind::UdpOut)
            .filter_map(|record| parse_packet(&record.bytes).ok().map(|p| (record, p)))
            .find(|(_, packet)| {
                packet.id == ObjectUpdate::ID
                    && packet.decode::<ObjectUpdate>().is_ok_and(|update| {
                        update
                            .object_data
                            .iter()
                            .any(|block| block.id == ids.unnamed.local)
                    })
            })
            .expect("the run carried the root's block");
        let published = walk
            .received(&found.1, found.0)
            .expect("an object update is read");
        assert_eq!(
            published.len(),
            1,
            "the root is one block in its own datagram"
        );
        let republished = ObjectUpdate::decode(&published[0].body).expect("the body decodes");
        let name = String::from_utf8_lossy(&republished.object_data[0].name_value);
        assert!(
            name.contains(UNNAMED_UUID),
            "the published name value carries the one masked id: {name:?}"
        );
        assert!(
            !name.contains(&ids.unannounced_item.hyphenated().to_string()),
            "the published name value still carries the uuid the run drew: {name:?}"
        );
    }

    /// A parent change is not an exact repeat, so reversing two objects' initial
    /// blocks does not move their names.
    ///
    /// The review's second construction of 29 December at 08:27: two otherwise
    /// identical objects with the same parent, then an update clearing only the
    /// second object's parent. The pin writes the parent part's local id into the
    /// block at `LLClientView.cs` 7731 and the publishing walk maps it through the
    /// local token map, so the cleared parent publishes a second entry the
    /// comparison keeps; the ranking's repeat check asked a normalisation in which
    /// every parent is zero, so it lowered that second block out of the sequence
    /// the names are sorted by. The two objects then tied on their whole sequence
    /// and the tie fell to arrival order, which reversed the two names and made
    /// the document depend on how the batcher divided one `12`.
    #[test]
    fn a_parent_change_is_not_an_exact_repeat_and_reversing_the_blocks_does_not_move_a_name() {
        let plain = Knobs {
            placement: Placement::ParentTransition,
            ..Knobs::default()
        };
        let reversed = Knobs {
            placement: Placement::ParentTransitionReversed,
            ..Knobs::default()
        };
        // The two tapes are the same blocks in the other order, so each object's
        // own history is one history and only the division differs.
        assert_ne!(
            tape(plain, 1),
            tape(reversed, 1),
            "the two synthetic runs are not the same bytes in the other order"
        );
        for seed in 1..=SEEDS {
            assert_eq!(
                read_of(plain, seed),
                read_of(reversed, seed),
                "seed {seed}: a parent change the comparison keeps must not move a name"
            );
        }
    }

    /// A changed sound and a changed owner are changes the comparison keeps and
    /// the ranking must not lower out, either.
    ///
    /// The review's second finding named the parent, and [`RepeatKey`] carries it.
    /// The other two ids the same normalisation collapses were measured on this
    /// branch and behave the same way: [`masked_block`] gives an owner and a sound
    /// the window has not named nil through `token_or_nil` while
    /// [`Walk::object_update_blocks`] publishes a token for each, so each change
    /// survives the document and fell out of the sequence the names are sorted by.
    /// The construction is the review's own with the changed field standing in for
    /// the parent: two otherwise identical objects, an update changing one field of
    /// the second alone, and the two initial blocks in the other order.
    ///
    /// The owner case needs both owners unregistered and neither of them the harness
    /// account. An owner that *is* [`Walk::owner`] publishes as [`ACCOUNT`], and
    /// `ACCOUNT` against nil moves the normalised bytes on its own, so that change
    /// never reaches the rule and passes whatever the key held: measured, an owner
    /// moved off the harness account onto an unregistered one is green on all
    /// twenty-three seeds with the parent-only key.
    ///
    /// Every expectation here is the comparison's own output read back through
    /// [`compared`]; the test decodes nothing out of the tape.
    #[test]
    fn a_changed_sound_and_a_changed_owner_are_not_exact_repeats_either() {
        #[derive(Clone, Copy, PartialEq, Eq)]
        enum Field {
            Sound,
            Owner,
        }

        let run = |field: Field, reversed: bool, seed: u128| -> Vec<Record> {
            with_extra(seed, |tape, ids| {
                let mut a = prim(
                    ids,
                    0x51_0000 | seed as u32,
                    Uuid::from_u128((0x51u128 << 120) | (seed << 64)),
                    0x50,
                );
                let mut b = prim(
                    ids,
                    0x52_0000 | seed as u32,
                    Uuid::from_u128((0x52u128 << 120) | (seed << 64)),
                    0x50,
                );
                if field == Field::Owner {
                    // Neither is the harness account, so each masks to nil and each
                    // publishes as a token of its own.
                    let other = Uuid::from_u128((0x54u128 << 120) | (seed << 64));
                    a.owner_id = other;
                    b.owner_id = other;
                }
                let mut blocks = vec![a, b];
                if reversed {
                    blocks.reverse();
                }
                tape.recv(&update(ids, blocks));
                let mut changed = prim(
                    ids,
                    0x52_0000 | seed as u32,
                    Uuid::from_u128((0x52u128 << 120) | (seed << 64)),
                    0x50,
                );
                match field {
                    Field::Sound => {
                        changed.sound = Uuid::from_u128((0x53u128 << 120) | (seed << 64))
                    }
                    Field::Owner => {
                        changed.owner_id = Uuid::from_u128((0x56u128 << 120) | (seed << 64))
                    }
                }
                tape.recv(&update(ids, vec![changed]));
            })
        };
        let compared_run = |field: Field, reversed: bool, seed: u128| -> String {
            serde_json::to_string_pretty(&read(&held(&run(field, reversed, seed))))
                .expect("a compared document prints")
        };

        for field in [Field::Sound, Field::Owner] {
            // The two tapes are the same blocks in the other order, so each object's
            // own history is one history and only the division differs.
            assert_ne!(
                run(field, false, 1),
                run(field, true, 1),
                "the two synthetic runs are not the same bytes in the other order"
            );
            for seed in 1..=SEEDS {
                assert_eq!(
                    compared_run(field, false, seed),
                    compared_run(field, true, seed),
                    "seed {seed}: a change the comparison keeps must not move a name"
                );
            }
        }
    }

    /// Two objects with exchanged content stay red, where the window has named
    /// them before their blocks.
    ///
    /// This is the guard on the naming pass rather than a witness of it. An
    /// object an earlier entry has named keeps the name it was given there, so
    /// exchanging what the two carry moves content under a fixed name and must
    /// remain a difference; the arrival order does not change here, and each
    /// object keeps its own local id and its own uuid, so what moves is the
    /// content and nothing else.
    ///
    /// **The exchange is observable only where something has named the objects**,
    /// and both halves are asserted here. With the two kills removed the same
    /// exchange publishes one document either way: the naming pass hands each
    /// object the name its own content sorts to, the raw ids are masked out of
    /// the digest that decides it, and two objects nothing else in the window
    /// names therefore sort to the same names however their content is divided
    /// between them. It is a limit of the masking and not of the ordering, and
    /// [docs/found/Q571g.md](../../../docs/found/Q571g.md) records it with the
    /// twelve-case grid the limit was measured over.
    #[test]
    fn two_objects_with_exchanged_content_stay_red_where_an_earlier_entry_has_named_them() {
        const SEED: u128 = 1;
        let ids = ids(SEED);
        let first = (
            0x4500_0000u32 | SEED as u32,
            Uuid::from_u128((0x45u128 << 120) | (SEED << 64)),
        );
        let second = (
            0x4600_0000u32 | SEED as u32,
            Uuid::from_u128((0x46u128 << 120) | (SEED << 64)),
        );
        let build = |exchanged: bool, named: bool| {
            let mut tape = Tape::new(SEED);
            window(&mut tape, Knobs::default(), &ids);
            // A kill each, ahead of the blocks: the window has then named both
            // objects before either block reaches it, and neither name is the one
            // its content would have sorted to.
            if named {
                tape.recv(&kill(first.0));
                tape.recv(&kill(second.0));
            }
            tape.recv(&update(
                &ids,
                vec![
                    prim(&ids, first.0, first.1, if exchanged { 0x60 } else { 0x50 }),
                    prim(
                        &ids,
                        second.0,
                        second.1,
                        if exchanged { 0x50 } else { 0x60 },
                    ),
                ],
            ));
            cleanup(&mut tape, &ids);
            read(&held(&tape.records))
        };
        let group = number(ObjectUpdate::ID).to_string();
        let published = |view: &Value| -> Vec<(u64, String)> {
            view["received"][group.as_str()]
                .as_array()
                .expect("the object update group is a list")
                .iter()
                .rev()
                .take(2)
                .map(|entry| {
                    (
                        entry["object"]
                            .as_u64()
                            .expect("an object update entry names its object"),
                        entry["sha256"]
                            .as_str()
                            .expect("a block past the literal bound is a digest")
                            .to_string(),
                    )
                })
                .collect()
        };

        let forward = published(&build(false, true));
        let exchanged = published(&build(true, true));
        assert_eq!(forward.len(), 2, "both objects are published");
        assert_eq!(
            forward.iter().map(|entry| entry.0).collect::<Vec<_>>(),
            exchanged.iter().map(|entry| entry.0).collect::<Vec<_>>(),
            "the kills named both objects, so neither name moves when their content is exchanged"
        );
        assert_ne!(
            forward
                .iter()
                .map(|entry| entry.1.clone())
                .collect::<Vec<_>>(),
            exchanged
                .iter()
                .map(|entry| entry.1.clone())
                .collect::<Vec<_>>(),
            "exchanging what the two carry is a difference and stays one"
        );

        // The other half of the limit, and a limit rather than a pass. With the
        // two kills removed nothing in the window has named the two objects, so
        // their names come out of the digest sort — and that digest masks out
        // each object's own uuid and local id, which are the only bytes an
        // exchange moves. The exchange therefore carries the names with the
        // content and publishes one document either way.
        //
        // Asserted so that the limit is witnessed and not only described in
        // [docs/found/Q571g.md](../../../docs/found/Q571g.md), and so that a
        // comparator which ever does observe an exchange has to come and change
        // this assertion rather than do it quietly. Closing it needs a
        // reproducible object identity, and none exists across a C# recording
        // and a Ferroan one, which is why it is recorded as a limit.
        assert_eq!(
            compared(&build(false, false)).expect("the unnamed control reads"),
            compared(&build(true, false)).expect("the unnamed exchange reads"),
            "where nothing has named the two objects an exchange of their content \
             is not observable, because the digest that orders their names masks \
             out the only bytes an exchange moves"
        );
    }

    /// Two objects whose first blocks are indistinguishable once masked are
    /// ordered by their whole sequences, which is the ruling's first tie rule:
    /// equal first blocks that lead to different sequences are sorted by the
    /// sequence.
    ///
    /// Each object carries two blocks in a `12` of its own, and the two first
    /// blocks differ only in the ids the mask zeroes, so their digests are equal
    /// and the tie falls to the second's. Reversing which object arrives first
    /// changes neither object's own sequence.
    ///
    /// The tie is asserted on the masked block and not on the document, because
    /// a published digest carries the object's own name and so two blocks that
    /// mask alike still publish differently. Without that assertion this test
    /// would pass on a comparator that sorted by the first digest alone, which
    /// is the rule it is meant to tell apart.
    #[test]
    fn objects_whose_first_blocks_are_indistinguishable_are_ordered_by_their_sequences() {
        const SEED: u128 = 1;
        let ids = ids(SEED);
        let first = (
            0x4700_0000u32 | SEED as u32,
            Uuid::from_u128((0x47u128 << 120) | (SEED << 64)),
        );
        let second = (
            0x4800_0000u32 | SEED as u32,
            Uuid::from_u128((0x48u128 << 120) | (SEED << 64)),
        );
        let a_first = prim(&ids, first.0, first.1, 0x50);
        let a_second = prim(&ids, first.0, first.1, 0x60);
        let b_first = prim(&ids, second.0, second.1, 0x50);
        let b_second = prim(&ids, second.0, second.1, 0x70);
        let region = object_update::RegionData {
            region_handle: ids.handle,
            time_dilation: ids.dilation,
        };
        let named = |block: &object_update::ObjectData| {
            digest32(&masked_block(block, &region, &Tokens::default(), owner()))
        };
        assert_eq!(
            named(&a_first),
            named(&b_first),
            "the two objects' first blocks mask alike, which is the tie"
        );
        assert_ne!(
            named(&a_second),
            named(&b_second),
            "and their second blocks do not, which is what breaks the tie"
        );

        let build = |reversed: bool| {
            let mut tape = Tape::new(SEED);
            window(&mut tape, Knobs::default(), &ids);
            if reversed {
                tape.recv(&update(&ids, vec![b_first.clone(), b_second.clone()]));
                tape.recv(&update(&ids, vec![a_first.clone(), a_second.clone()]));
            } else {
                tape.recv(&update(&ids, vec![a_first.clone(), a_second.clone()]));
                tape.recv(&update(&ids, vec![b_first.clone(), b_second.clone()]));
            }
            cleanup(&mut tape, &ids);
            read(&held(&tape.records))
        };
        let group = number(ObjectUpdate::ID).to_string();
        let mut objects: Vec<u64> = build(false)["received"][group.as_str()]
            .as_array()
            .expect("the object update group is a list")
            .iter()
            .rev()
            .take(4)
            .map(|entry| {
                entry["object"]
                    .as_u64()
                    .expect("an object update entry names its object")
            })
            .collect();
        objects.sort_unstable();
        assert_eq!(objects.len(), 4, "both objects publish two blocks each");
        assert_eq!(
            objects[0], objects[1],
            "one object publishes both of its blocks"
        );
        assert_eq!(objects[2], objects[3], "and so does the other");
        assert_ne!(
            objects[1], objects[2],
            "and the two are published under two names, so the pair below can tell them apart"
        );
        assert_eq!(
            compared(&build(false)).expect("the forward run reads"),
            compared(&build(true)).expect("the reversed run reads"),
            "reversing which object arrives first is not a difference once the sequence breaks \
             the tie; a comparator that sorted by the first digest alone would read the stable \
             sort's arrival order and part here"
        );
    }

    /// An item the window has named stays visible in the ranking input, so a real
    /// reassignment between two items is a difference.
    ///
    /// The review's first finding closes by announcing every id the window names
    /// before any block is digested, so an `AttachItemID` under an item a later
    /// request names now reaches the mask as an id the maps hold and leaves as the
    /// token it publishes under. The two blocks below carry two named items and
    /// mask differently, which is the other half of the fix: an unnamed item is
    /// invisible and a named one is not.
    #[test]
    fn an_item_the_window_has_named_stays_visible_in_the_ranking_input() {
        let ids = ids(1);
        let region = object_update::RegionData {
            region_handle: ids.handle,
            time_dilation: ids.dilation,
        };
        let mut tokens = Tokens::default();
        tokens.uuid(ids.item);
        tokens.uuid(ids.second_item);
        let one = prim_named(&ids, ids.later[0].local, ids.later[0].uuid, 0x50, ids.item);
        let two = prim_named(
            &ids,
            ids.later[1].local,
            ids.later[1].uuid,
            0x50,
            ids.second_item,
        );
        assert_ne!(
            masked_block(&one, &region, &tokens, owner()),
            masked_block(&two, &region, &tokens, owner()),
            "two named items are two ids, and a reassignment between them must stay visible"
        );
    }

    /// An item the window has not named is one stable value, and not the bytes it
    /// was drawn with.
    ///
    /// The same two blocks with the maps empty: neither item is an id any packet
    /// has announced, so both leave as [`UNNAMED_UUID`] and the two mask alike.
    /// That is the ruling's one stable masked value, and it is what the review's
    /// first construction needed — a digest carrying the raw uuid carried bytes no
    /// two runs share and moved the object's rank with them.
    #[test]
    fn an_item_the_window_has_not_named_is_one_stable_value() {
        let ids = ids(1);
        let region = object_update::RegionData {
            region_handle: ids.handle,
            time_dilation: ids.dilation,
        };
        let one = prim_named(&ids, ids.later[0].local, ids.later[0].uuid, 0x50, ids.item);
        let two = prim_named(
            &ids,
            ids.later[1].local,
            ids.later[1].uuid,
            0x50,
            ids.second_item,
        );
        assert_eq!(
            masked_block(&one, &region, &Tokens::default(), owner()),
            masked_block(&two, &region, &Tokens::default(), owner()),
            "an item no packet has named carries no bytes of its own into the digest"
        );
    }

    /// Two objects that cannot be told apart keep the order they arrived in,
    /// which is the ruling's second tie rule, and the order is the one fact about
    /// them the document cannot show.
    ///
    /// Their masked blocks are equal in every field the mask leaves, so their
    /// whole sequences are equal too and the sort is stable: neither object can
    /// be read off the document as the first of the two, and neither arrival
    /// order reads differently from the other. What the rule has to get right is
    /// that they are published as two objects and not as one, which the repeat
    /// discount could do to them since their entries differ only in the name.
    #[test]
    fn objects_that_cannot_be_told_apart_keep_the_order_they_arrived_in() {
        const SEED: u128 = 1;
        let ids = ids(SEED);
        let first = (
            0x4900_0000u32 | SEED as u32,
            Uuid::from_u128((0x49u128 << 120) | (SEED << 64)),
        );
        let second = (
            0x4a00_0000u32 | SEED as u32,
            Uuid::from_u128((0x4au128 << 120) | (SEED << 64)),
        );
        let a = prim(&ids, first.0, first.1, 0x50);
        let b = prim(&ids, second.0, second.1, 0x50);
        let region = object_update::RegionData {
            region_handle: ids.handle,
            time_dilation: ids.dilation,
        };
        assert_eq!(
            digest32(&masked_block(&a, &region, &Tokens::default(), owner())),
            digest32(&masked_block(&b, &region, &Tokens::default(), owner())),
            "the two blocks mask alike, so their whole sequences are equal and the tie stands"
        );

        let build = |reversed: bool| {
            let mut blocks = vec![a.clone(), b.clone()];
            if reversed {
                blocks.reverse();
            }
            let mut tape = Tape::new(SEED);
            window(&mut tape, Knobs::default(), &ids);
            tape.recv(&update(&ids, blocks));
            cleanup(&mut tape, &ids);
            read(&held(&tape.records))
        };
        let group = number(ObjectUpdate::ID).to_string();
        let objects: Vec<u64> = build(false)["received"][group.as_str()]
            .as_array()
            .expect("the object update group is a list")
            .iter()
            .rev()
            .take(2)
            .map(|entry| {
                entry["object"]
                    .as_u64()
                    .expect("an object update entry names its object")
            })
            .collect();
        assert_eq!(objects.len(), 2, "both objects are published");
        assert_ne!(
            objects[0], objects[1],
            "two objects that cannot be told apart are still two objects, and neither entry is \
             a repeat of the other so the discount does not lower one away"
        );
        assert_eq!(
            build(false),
            build(true),
            "neither arrival order reads differently, so the stable sort's arrival order is the \
             one the ruling asks for and the document cannot contradict it"
        );
    }

    /// The two packet types the C# recording at the pin never produced, so the
    /// only evidence their readers work is a synthetic run: an alert and a terse
    /// object update, both inside the window, with their ids tokenised.
    #[test]
    fn an_alert_and_a_terse_update_are_published_with_their_ids_tokenised() {
        fn extra(tape: &mut Tape, ids: &Ids) {
            tape.recv(&AgentAlertMessage {
                agent_data: agent_alert_message::AgentData {
                    agent_id: ids.owner,
                },
                alert_data: agent_alert_message::AlertData {
                    modal: false,
                    message: format!("{} refused", ids.item).into_bytes(),
                },
            });
            tape.recv(&ImprovedTerseObjectUpdate {
                region_data: improved_terse_object_update::RegionData {
                    region_handle: ids.handle,
                    time_dilation: ids.dilation,
                },
                object_data: vec![improved_terse_object_update::ObjectData {
                    data: {
                        let mut data = ids.local.to_le_bytes().to_vec();
                        data.extend_from_slice(ids.item.as_bytes());
                        data
                    },
                    texture_entry: Vec::new(),
                }],
                omitted_trailing_blocks: 0,
            });
        }
        let first = select(&with_extra(1, extra))
            .expect("a synthetic run reads")
            .0;
        let second = select(&with_extra(2, extra))
            .expect("a synthetic run reads")
            .0;
        assert_eq!(
            serde_json::to_string_pretty(&first).expect("prints"),
            serde_json::to_string_pretty(&second).expect("prints"),
            "the two runs must compare green"
        );
        assert_eq!(first["counts"]["135"], json!(1));
        assert_eq!(first["counts"]["15"], json!(1));
        let ids = ids(1);
        // Both bodies are short enough to be published as literals, so the
        // masking can be read: the account stands in for the owner, and neither
        // run's own item id nor its own local id survives.
        let alert = first["received"]["135"][0]["body"]
            .as_str()
            .expect("a short body is a literal");
        assert!(alert.contains(&hex(ACCOUNT.as_bytes())), "{alert}");
        assert!(
            !alert.contains(&hex(ids.item.as_bytes()))
                && !alert.contains(&hex(ids.item.hyphenated().to_string().as_bytes())),
            "{alert}"
        );
        let terse = first["received"]["15"][0]["body"]
            .as_str()
            .expect("a short body is a literal");
        // The region handle is masked to zero and the time dilation to its
        // maximum, so the body opens with the two masked fields.
        assert!(terse.starts_with("0000000000000000ffff"), "{terse}");
        assert!(
            !terse.contains(&hex(ids.local.to_le_bytes().as_slice())),
            "{terse}"
        );
        assert!(!terse.contains(&hex(ids.item.as_bytes())), "{terse}");
    }

    /// The Ferroan side of `extract` compares against the committed fixture and,
    /// on a mismatch, writes this run's document beside the error. This holds the
    /// report a real mismatch produces.
    #[test]
    fn a_ferroan_run_that_differs_reports_where_and_leaves_its_document() {
        let dir = std::env::temp_dir().join(format!("ferroan-attach-{}", std::process::id()));
        if dir.exists() {
            fs::remove_dir_all(&dir).expect("a scratch directory from an earlier run goes");
        }
        fs::create_dir_all(&dir).expect("a scratch directory");
        let records = tape(
            Knobs {
                point: 6,
                ..Knobs::default()
            },
            1,
        );
        fs::write(
            dir.join("capture-udp.cap"),
            write_capture(&records).expect("frames"),
        )
        .expect("the capture is on disk");
        let error = extract(&dir, true).expect_err("the fixture is the C# one, not this run's");
        fs::remove_dir_all(&dir).expect("the scratch directory goes");
        assert!(error.contains("the first difference is at line"), "{error}");
        assert!(error.contains("attach-ferroan.json"), "{error}");
    }

    /// Three of the eight C# runs measured at the pin brought a `12` back
    /// byte-identical to one the same run had already sent, under a different
    /// sequence number 91 ms later, which is not a circuit retransmission. This
    /// is that datagram arriving twice: the document carries both and the
    /// comparison reads one.
    #[test]
    fn an_object_update_a_run_already_sent_is_in_the_document_and_out_of_the_comparison() {
        let plain = document(Knobs::default(), 7);
        let twice = held(&with_extra(7, |tape, ids| {
            tape.recv(&update(ids, vec![prim(ids, ids.local, ids.object, 0x50)]));
        }));
        let group = number(ObjectUpdate::ID).to_string();
        assert_eq!(
            twice["received"][group.as_str()]
                .as_array()
                .expect("a list")
                .len(),
            plain["received"][group.as_str()]
                .as_array()
                .expect("a list")
                .len()
                + 1,
            "the window carried one more object update"
        );
        assert_eq!(read(&twice), read(&plain), "and the comparison did not");
    }

    /// `SceneObjectGroup.cs` 3043–3046 sends a kill at once *and* enqueues a
    /// delayed one, so the fixture's own `16` group carries two kills of each
    /// object, and one run carried three of one. A repeat of a kill is out of the
    /// comparison for the same reason.
    #[test]
    fn a_kill_a_run_already_sent_is_in_the_document_and_out_of_the_comparison() {
        let plain = document(Knobs::default(), 7);
        let twice = held(&with_extra(7, |tape, ids| {
            tape.recv(&kill(ids.local));
        }));
        let group = number(KillObject::ID).to_string();
        assert_eq!(
            twice["received"][group.as_str()]
                .as_array()
                .expect("a list")
                .len(),
            plain["received"][group.as_str()]
                .as_array()
                .expect("a list")
                .len()
                + 1,
            "the window carried one more kill"
        );
        assert_eq!(read(&twice), read(&plain), "and the comparison did not");
    }

    /// The exemption is for an entry identical to one already read and not for a
    /// group of a shape. One state byte off is a different block, and the `12`
    /// group reads it however many of its own repeats it holds.
    #[test]
    fn an_object_update_one_byte_off_is_not_a_repeat() {
        let plain = read(&document(Knobs::default(), 7));
        let other = held(&with_extra(7, |tape, ids| {
            tape.recv(&update(ids, vec![prim(ids, ids.local, ids.object, 0x51)]));
        }));
        assert_ne!(plain, read(&other), "the comparison saw the extra block");
    }

    /// The manager's ruling on the division: no viewer depends on how the object
    /// blocks are divided over the messages, and the pin's own division is not
    /// the same in every run. The pin rezzes both attachments inside one handler
    /// call and its batcher carries both blocks in one datagram; this side rezzes
    /// one attachment per job ([D6]) and the same two blocks arrive in two. The
    /// document holds blocks and not messages, so the two runs are one document —
    /// and the two runs really did carry a different number of messages, which is
    /// the witness that the division is what changed and not the absence of one.
    #[test]
    fn the_two_divisions_of_one_set_of_blocks_are_one_document() {
        let together = tape(Knobs::default(), 1);
        let divided = tape(
            Knobs {
                divided: true,
                ..Knobs::default()
            },
            1,
        );
        assert_ne!(
            together, divided,
            "the two runs are not the same datagrams: one carries the 396's two \
             blocks in one message and the other in two"
        );
        let together = held(&together);
        let divided = held(&divided);
        let group = number(ObjectUpdate::ID).to_string();
        assert_eq!(
            together["received"][group.as_str()],
            divided["received"][group.as_str()],
            "the same blocks in the same order, whatever message divided them"
        );
        assert_eq!(
            together["counts"][group.as_str()],
            divided["counts"][group.as_str()],
            "and the count reads blocks, not messages, so the division leaves no \
             trace in it either"
        );
        assert_eq!(
            read(&together),
            read(&divided),
            "so the comparison reads one document"
        );
    }

    /// A mutation of one byte in one block shows it, and taking the messages
    /// apart does not hide it: the byte is inside the first of the two blocks a
    /// datagram carries, in the run that divides them.
    #[test]
    fn one_byte_of_one_block_of_a_divided_run_is_a_difference() {
        let divided = Knobs {
            divided: true,
            ..Knobs::default()
        };
        let plain = read(&document(divided, 1));
        let mutated = read(&document(
            Knobs {
                mutate: true,
                ..divided
            },
            1,
        ));
        assert_ne!(plain, mutated, "the comparison saw the changed byte");
    }

    /// The split is not a way for a missing object to pass: `lose` leaves out the
    /// second prim's block, and the run that divides the two is still red.
    #[test]
    fn a_missing_object_in_a_divided_run_is_a_difference() {
        let divided = Knobs {
            divided: true,
            ..Knobs::default()
        };
        let both = read(&document(divided, 1));
        let one = read(&document(
            Knobs {
                lose: true,
                ..divided
            },
            1,
        ));
        assert_ne!(both, one, "the comparison saw the missing object");
    }

    /// The `object` key is what lets the comparison read objects rather than
    /// messages, so it has to name the object and name it the same way wherever
    /// the object appears. The window rezzes `ids.local` after the 395 and after
    /// the 397 and again inside the 396, so three of its four blocks are one
    /// prim, and the 396's second block is the other.
    #[test]
    fn an_object_block_names_the_object_it_belongs_to() {
        let document = document(Knobs::default(), 7);
        let group = number(ObjectUpdate::ID).to_string();
        let entries = document["received"][group.as_str()]
            .as_array()
            .expect("a list");
        let objects: Vec<u64> = entries
            .iter()
            .map(|entry| {
                entry["object"]
                    .as_u64()
                    .expect("an object block names its object")
            })
            .collect();
        assert_eq!(objects.len(), entries.len(), "one number per block");
        let one = objects[0];
        let two = objects[2];
        assert_eq!(
            objects,
            vec![one, one, two, one, two, one],
            "the prim the window rezzes at the 395, the 396, the 397 and the 112 \
             carries one number through all four, and the second prim's two \
             blocks carry another"
        );
        assert_ne!(one, two, "the two prims are one object each");
        for (name, list) in document["received"].as_object().expect("a map") {
            if name == &group {
                continue;
            }
            assert!(
                list.as_array()
                    .expect("a list")
                    .iter()
                    .all(|entry| entry.get("object").is_none()),
                "the {name} group names an object, and only an object update \
                 block does"
            );
        }
    }

    /// `270` is one per action, never differed across the runs measured and is not
    /// exempt: a repeat of one is a difference the comparison reports.
    #[test]
    fn a_repeat_in_a_group_the_pin_holds_still_about_is_a_difference() {
        let plain = read(&document(Knobs::default(), 7));
        let twice = held(&with_extra(7, |tape, ids| {
            tape.recv(&removed(ids, ids.second_item));
        }));
        let group = number(RemoveInventoryItem::ID).to_string();
        assert_eq!(
            twice["received"][group.as_str()]
                .as_array()
                .expect("a list")
                .len(),
            plain["received"][group.as_str()]
                .as_array()
                .expect("a list")
                .len()
                + 1,
            "the window carried one more remove"
        );
        assert_ne!(plain, read(&twice), "and the comparison saw it");
    }

    /// The received types whose entries publish the object their block belongs
    /// to. A `12` and a `13` both do, because both carry object blocks and
    /// `CreateCompressedUpdateBlockZC` writes the part uuid and the local id into
    /// the compressed block's own data (`LLClientView.cs` 8167–8168, 8329–8330);
    /// every other received type publishes none.
    fn named_object_types() -> [String; 2] {
        [
            number(ObjectUpdate::ID).to_string(),
            number(ObjectUpdateCompressed::ID).to_string(),
        ]
    }

    /// The shape rule for one received entry: an entry of a type in `named`
    /// carries its object as a number, and an entry of any other type carries no
    /// such key. Both halves bite. The first is a block the split lost, and the
    /// comparison reads objects rather than messages, so a block with no name is
    /// one it cannot place; the second is a key the comparator does not write, so
    /// an entry carrying one was hand-edited or published by something else.
    fn names_its_object(name: &str, entry: &Value, named: &[String]) -> Result<(), String> {
        match (named.iter().any(|id| id == name), entry.get("object")) {
            (true, Some(object)) => object
                .as_u64()
                .map(|_| ())
                .ok_or_else(|| format!("{entry} names an object that is not a number")),
            (true, None) => Err(format!("{entry} is an object block and names no object")),
            (false, Some(object)) => Err(format!("{entry} of type {name} names {object}")),
            (false, None) => Ok(()),
        }
    }

    /// The committed fixture is the C# recording at the pin and every Ferroan run
    /// compares against it. This holds the shape the comparator writes into it,
    /// so a hand edit that breaks one is caught without a live run.
    #[test]
    fn the_committed_fixture_holds_the_shape_the_comparator_writes() {
        let stored: Value = serde_json::from_str(include_str!("../../fixtures/attach/attach.json"))
            .expect("the fixture is JSON");
        let sent = stored["sent"].as_array().expect("sent is a list");
        assert_eq!(sent.len(), SENT.len());
        let types: Vec<u32> = sent
            .iter()
            .map(|entry| entry["type"].as_u64().expect("a type") as u32)
            .collect();
        assert_eq!(
            types,
            SENT.iter().map(|id| number(*id)).collect::<Vec<u32>>()
        );
        let received = stored["received"].as_object().expect("received is a map");
        let updates = number(ObjectUpdate::ID).to_string();

        let mut entries: Vec<&Value> = sent.iter().collect();
        for list in received.values() {
            entries.extend(list.as_array().expect("a type holds a list"));
        }
        for entry in &entries {
            assert!(entry.get("type").is_some(), "{entry}");
            let flags = entry["flags"].as_u64().expect("flags") as u8;
            assert_eq!(
                flags & !PUBLISHED,
                0,
                "{entry} carries a header bit it drops"
            );
            let len = entry["len"].as_u64().expect("len") as usize;
            match (entry.get("body"), entry.get("sha256")) {
                (Some(body), None) => {
                    let body = body.as_str().expect("a body is hex");
                    assert!(body.len().is_multiple_of(2), "{entry}");
                    assert_eq!(body.len() / 2, len, "{entry}");
                    assert!(len <= LITERAL, "{entry} is published as a digest");
                }
                (None, Some(digest)) => {
                    let digest = digest.as_str().expect("a digest is hex");
                    assert_eq!(digest.len(), 64, "{entry}");
                    assert!(len > LITERAL, "{entry} is published whole");
                }
                _ => panic!("{entry} carries neither or both of body and sha256"),
            }
        }

        // An object update block and a compressed one each name the object their
        // block belongs to, and every one of them does: the comparison reads
        // objects rather than messages, so an entry of either type carrying no
        // `object` is a block the split lost, and an entry of any other type
        // carrying the key is one the comparator does not write.
        let named = named_object_types();
        for (name, list) in received {
            for entry in list.as_array().expect("a type holds a list") {
                if let Err(error) = names_its_object(name, entry, &named) {
                    panic!("{error}");
                }
            }
        }
        assert!(
            received
                .get(&updates)
                .and_then(Value::as_array)
                .is_some_and(|list| !list.is_empty()),
            "the fixture holds no object update block, so it does not witness the split"
        );

        // The counts are the two lists, counted.
        let counts = stored["counts"].as_object().expect("counts is a map");
        let mut tallied: BTreeMap<String, usize> = BTreeMap::new();
        for entry in sent {
            *tallied.entry(entry["type"].to_string()).or_default() += 1;
        }
        for (r#type, list) in received {
            *tallied.entry(r#type.clone()).or_default() +=
                list.as_array().expect("a type holds a list").len();
        }
        for (key, value) in counts {
            let expected = tallied.get(key).copied().unwrap_or(0);
            assert_eq!(
                value.as_u64().expect("a count") as usize,
                expected,
                "count {key} disagrees with the lists"
            );
        }
        for id in SENT.iter().chain(RECEIVED.iter()) {
            assert!(
                counts.contains_key(&number(*id).to_string()),
                "no count for packet {}",
                number(*id)
            );
        }
        // Stated rather than left to be discovered: the loop above never reaches
        // the compressed type, because this recording holds no `13`. The test
        // beside it witnesses that half.
        assert!(
            received
                .get(&number(ObjectUpdateCompressed::ID).to_string())
                .and_then(Value::as_array)
                .is_none_or(|list| list.is_empty()),
            "this recording carries a compressed block, so the fixture witnesses \
             that half of the shape rule itself"
        );
    }

    /// The half of the shape rule the committed fixture cannot reach. No measured
    /// run of this scenario produced a `13`, so the fixture's `received` map holds
    /// no compressed entry and a comparator that stopped publishing the object on
    /// one would stay green there. Both directions are witnessed here on synthetic
    /// entries instead: a compressed block naming its object passes, one naming
    /// none fails, and a type that publishes none fails when it carries the key.
    #[test]
    fn the_shape_rule_reaches_the_compressed_type_the_fixture_holds_none_of() {
        let named = named_object_types();
        let compressed = named[1].clone();
        let clear = number(ClearFollowCamProperties::ID).to_string();

        let mut block = serde_json::Map::new();
        block.insert("type".into(), json!(number(ObjectUpdateCompressed::ID)));
        block.insert("object".into(), json!(7));
        assert!(
            names_its_object(&compressed, &Value::Object(block), &named).is_ok(),
            "a compressed block names its object as a `12` does"
        );

        let mut anonymous = serde_json::Map::new();
        anonymous.insert("type".into(), json!(number(ObjectUpdateCompressed::ID)));
        let error = names_its_object(&compressed, &Value::Object(anonymous), &named)
            .expect_err("a compressed block that names no object");
        assert!(error.contains("names no object"), "and it says so: {error}");

        let mut stranger = serde_json::Map::new();
        stranger.insert("type".into(), json!(number(ClearFollowCamProperties::ID)));
        stranger.insert("object".into(), json!(7));
        let error = names_its_object(&clear, &Value::Object(stranger), &named)
            .expect_err("a type that publishes no object carrying the key");
        assert!(error.contains("names 7"), "and it says so: {error}");
    }

    /// The rule bites on the recording and not only on a synthetic tape. The pin
    /// designs two kills of each object (`SceneObjectGroup.cs` 3043–3046), so the
    /// committed fixture's own `16` group carries identical entries, and it
    /// re-sends blocks it has already sent, so its `12` group does too: one of
    /// each object's blocks comes back byte-identical under a different sequence
    /// number. The comparison reads one of each and neither group holds a repeat
    /// after it.
    #[test]
    fn the_committed_fixture_reads_through_the_repeat_rule() {
        let stored: Value = serde_json::from_str(include_str!("../../fixtures/attach/attach.json"))
            .expect("the fixture is JSON");
        let view = read(&stored);
        let kills = number(KillObject::ID).to_string();
        let updates = number(ObjectUpdate::ID).to_string();

        for name in [&kills, &updates] {
            let held = stored["received"][name.as_str()]
                .as_array()
                .expect("a list");
            assert!(
                (0..held.len()).any(|i| (0..i).any(|j| held[i] == held[j])),
                "the fixture's {name} group holds no repeat, so the recording does not witness the rule"
            );
            let kept = view["received"][name.as_str()].as_array().expect("a list");
            assert!(
                (0..kept.len()).all(|i| (0..i).all(|j| kept[i] != kept[j])),
                "the comparison still holds a repeat of {name}"
            );
            assert!(
                kept.len() < held.len(),
                "the rule left nothing out of {name}"
            );
        }

        assert_eq!(view["sent"], stored["sent"], "the sent list is untouched");
        assert!(
            view.get("counts").is_none(),
            "the compared view carries no counts readout"
        );
    }

    /// The maps are keyed by the ids a datagram carries and not by its bytes,
    /// so the capture's own cap does not size them and the bound is checked
    /// against the inserter the window actually uses. This drives the check
    /// itself, over both of its arguments: the ids the maps hold and the ids
    /// [`Walk::name`] holds and has not handed out yet. The four tests after it
    /// drive [`select`], and the bound has four call sites: one in
    /// [`Walk::avatar_locals`], two in the naming pass — [`Walk::announce`] before
    /// it digests and [`Walk::survey`] as it reads — and one in the publishing
    /// walk. All four are witnessed, measured rather than assumed, by dropping
    /// each `room()` in turn: the first reddens
    /// `the_avatar_walk_refuses_past_the_token_bound`, the second
    /// `the_window_refuses_past_the_token_bound`, the third
    /// `the_naming_pass_refuses_past_the_token_bound` and the fourth
    /// `the_publishing_walk_refuses_past_the_token_bound`, one test each and no
    /// test twice.
    ///
    /// The publishing walk's had no witness until that last test existed. Dropping
    /// it left every other test green, because on the captures those built an
    /// earlier pass reached the bound first; the review's follow-up named the gap,
    /// and it was a gap in the witnesses and not in the bound.
    #[test]
    fn the_token_maps_refuse_past_their_bound() {
        let mut tokens = Tokens::default();
        assert!(tokens.room(0).is_ok(), "a fresh walk has room");
        // The maps' own count, one past the bound.
        let cap = u32::try_from(MAX_TOKENS).expect("the bound fits a u32");
        for id in 1..=cap + 1 {
            tokens.local(id);
        }
        let error = tokens
            .room(0)
            .expect_err("past the bound the read is refused");
        assert!(error.contains(ferroan_diag::LIVE_ATTACH_TOKENS), "{error}");
        assert!(
            error.contains(&(MAX_TOKENS + 1).to_string()),
            "the refusal names the count it saw: {error}"
        );

        // The naming pass's held count, which the maps do not carry: a room of
        // the bound itself in the maps and one surveyed object held refuses, and
        // the refusal names both counts and the two together. The maps stay
        // under the bound here, so this is the argument and not the inserter
        // that carries it.
        let mut tokens = Tokens::default();
        for id in 1..=cap {
            tokens.local(id);
        }
        assert!(
            tokens.room(0).is_ok(),
            "the maps at the bound have room for nothing held"
        );
        let error = tokens
            .room(2)
            .expect_err("an object the pass holds is counted with the maps");
        assert!(error.contains(&(MAX_TOKENS + 2).to_string()), "{error}");
        assert!(
            error.contains(&MAX_TOKENS.to_string()),
            "and it names the bound it was measured against: {error}"
        );
    }

    /// The bound on the read path, in the avatar walk. The limit's row says the
    /// check runs "once per datagram and before it is decoded, in all three
    /// passes over the capture", and a test that drives [`Tokens::room`] directly
    /// witnesses none of them. This one runs [`select`] over a file of avatar
    /// `ObjectUpdate`s past [`MAX_TOKENS`] distinct ids and expects the refusal
    /// naming the count the walk had reached — not the file's whole, which the
    /// trailing packets register and the walk never reads past the refusing
    /// datagram. Drop the `room()` call from [`Walk::avatar_locals`] and this
    /// goes red, measured — but not with another count. Without that pass the
    /// avatar ids are never registered, the bound is never crossed at all, and
    /// [`select`] reads to the end and fails on the packet list instead: "the run
    /// sent 0 of the module's six packets". The refusal this test asserts is the
    /// first one and not a later one carrying a bigger number.
    #[test]
    fn the_avatar_walk_refuses_past_the_token_bound() {
        // An avatar block is wide, so twenty per datagram stay well under
        // MAX_DATAGRAM — a datagram past it is refused by `parse_packet`, the
        // walk skips it and the bound never engages. The assert below keeps
        // that true if the template ever moves.
        const BLOCKS: usize = 20;
        let ids = ids(1);
        // The first packet count whose fresh ids put the walk past the bound,
        // and the count its refusal names.
        let crossed = MAX_TOKENS / BLOCKS + 1;
        let reached = crossed * BLOCKS;
        let mut tape = Tape::new(1);
        // Twenty-five packets past the crossing, so the file's whole registers
        // more than the walk had reached when it refused and the count the
        // refusal names tells the two call sites apart.
        for packet in 0..crossed + 25 {
            let blocks = (0..BLOCKS)
                .map(|index| object_update::ObjectData {
                    id: 0x5a00_0000 + (packet * BLOCKS + index) as u32,
                    p_code: PCODE_AVATAR,
                    ..Default::default()
                })
                .collect();
            tape.recv(&update(&ids, blocks));
        }
        assert!(
            tape.records
                .iter()
                .all(|record| record.bytes.len() <= ferroan_protocol::packet::MAX_DATAGRAM),
            "a synthetic datagram past MAX_DATAGRAM would be skipped by the walk"
        );
        let error = select(&tape.records).expect_err("past the bound the read is refused");
        assert!(error.contains(ferroan_diag::LIVE_ATTACH_TOKENS), "{error}");
        assert!(
            error.contains(&reached.to_string()),
            "the refusal names the count the walk had reached: {error}"
        );
    }

    /// The bound on the read path, in the window: the other of the two passes.
    /// A capture whose window registers past [`MAX_TOKENS`] distinct ids — one
    /// packet of the module to open the window, then kill packets of a
    /// datagram's worth of fresh locals each — is refused, and the refusal names
    /// the count the window had reached.
    ///
    /// The refusal comes from the naming pass, which reads the window first and
    /// holds no candidates here because a kill names no object the window has to
    /// order — and of the pass's two call sites it is [`Walk::announce`] that
    /// refuses, [`Walk::survey`] skipping every kill packet it reads. **This test
    /// witnesses the bound and that call site both**, which the reading written
    /// here before the mutation was driven had wrong: dropping the `room()` does
    /// leave the bound reached, but not at the count this test asserts. The pass
    /// then reads the whole window and registers every kill id, the publishing
    /// walk refuses with the file's whole — 100471 here against the 100216
    /// asserted — and the test goes red on the count rather than on the refusal.
    /// Dropping the publishing walk's `room()` instead leaves every other test
    /// green, the naming pass having refused this capture first. The survey's own
    /// call site and the pass's held count have their witness below.
    #[test]
    fn the_window_refuses_past_the_token_bound() {
        // A kill block is four bytes, so a datagram's worth is the encoder's
        // 255-block count byte; every packet's locals are fresh.
        const BLOCKS: usize = 255;
        let ids = ids(1);
        let mut tape = Tape::new(1);
        // 397 opens the window and registers exactly one id, the item's; the
        // agent id is the harness owner's, which the alias keeps out of the
        // maps.
        tape.send(&DetachAttachmentIntoInv {
            object_data: detach_attachment_into_inv::ObjectData {
                agent_id: ids.owner,
                item_id: ids.item,
            },
        });
        // The kills that put the window past the bound, plus the one whose top
        // the refusal fires at.
        let kills = (MAX_TOKENS - 1) / BLOCKS + 2;
        for packet in 0..kills {
            tape.recv(&KillObject {
                object_data: (0..BLOCKS)
                    .map(|index| kill_object::ObjectData {
                        id: 0x5b00_0000 + (packet * BLOCKS + index) as u32,
                    })
                    .collect(),
                omitted_trailing_blocks: 0,
            });
        }
        let error = select(&tape.records).expect_err("past the bound the read is refused");
        assert!(error.contains(ferroan_diag::LIVE_ATTACH_TOKENS), "{error}");
        // The item's uuid plus every kill id read before the refusing datagram.
        let reached = 1 + BLOCKS * ((MAX_TOKENS - 1) / BLOCKS + 1);
        assert!(
            error.contains(&reached.to_string()),
            "the refusal names the count the window had reached: {error}"
        );
    }

    /// The bound on the naming pass's own held count, which [`MAX_TOKENS`] does
    /// not reach on its own any more.
    ///
    /// The pass surveys the whole window before it hands out a name, so it holds
    /// every object it has surveyed and not yet named while it reads, and a
    /// capture of nothing but unseen objects grows that held count past the bound
    /// without growing the maps at all: [`Tokens::room`] takes the pass's count
    /// as well and reports the two together under [`ferroan_diag::LIVE_ATTACH_TOKENS`].
    /// The refusal here names the registered count, the held count and the two
    /// together, and the held count is past what the maps carry.
    ///
    /// This is the end-to-end witness **and** the witness of [`Walk::survey`]'s
    /// call site, which is what driving the mutation settled: it is the survey's
    /// `room()` and not [`Walk::announce`]'s that this capture refuses at, since
    /// every packet it holds is an object block and `announce` skips those. The
    /// argument's own witness is still [`the_token_maps_refuse_past_their_bound`],
    /// which drives `pending` directly over a room of the bound itself in the
    /// maps. With the survey's `room()` dropped the bound is still reached, but
    /// only in the publishing walk, and the count that walk names is the maps'
    /// whole rather than the held count: 100101 against the 100001 this test
    /// asserts, so the test goes red at the assertion below. The claim written
    /// here before the mutation was driven — that it would not go red, and would
    /// instead stop being a test of the bound — was wrong. The walk refuses before
    /// it decodes anything, so no body is published and the per-block scan against
    /// every uuid the maps hold never runs.
    #[test]
    fn the_naming_pass_refuses_past_the_token_bound() {
        // A full block is 340 bytes, so ten per datagram stay under MAX_DATAGRAM
        // and the assert below keeps that true if the template ever moves.
        const BLOCKS: usize = 10;
        let ids = ids(1);
        let mut tape = Tape::new(1);
        // 397 opens the window and registers exactly one id, the item's; the
        // agent id is the harness owner's, which the alias keeps out of the maps.
        tape.send(&DetachAttachmentIntoInv {
            object_data: detach_attachment_into_inv::ObjectData {
                agent_id: ids.owner,
                item_id: ids.item,
            },
        });
        // Every block names no parent, no sound and no owner but the harness
        // account's, which the alias keeps out of the maps, so a surveyed object
        // holds exactly the two ids it is named by and the count below is the
        // whole of it.
        let crossed = (MAX_TOKENS - 1) / (2 * BLOCKS) + 1;
        for packet in 0..crossed + 5 {
            let blocks = (0..BLOCKS)
                .map(|index| {
                    let fresh = packet * BLOCKS + index;
                    let mut block = prim(
                        &ids,
                        0x5c00_0000 + fresh as u32,
                        Uuid::from_u128((0x5cu128 << 120) | fresh as u128),
                        9,
                    );
                    block.parent_id = 0;
                    block.sound = Uuid::nil();
                    block
                })
                .collect();
            tape.recv(&update(&ids, blocks));
        }
        assert!(
            tape.records
                .iter()
                .all(|record| record.bytes.len() <= ferroan_protocol::packet::MAX_DATAGRAM),
            "a synthetic datagram past MAX_DATAGRAM would be skipped by the pass"
        );
        let error = select(&tape.records).expect_err("past the bound the read is refused");
        assert!(error.contains(ferroan_diag::LIVE_ATTACH_TOKENS), "{error}");
        // The item's uuid plus the two ids of every object surveyed before the
        // refusing datagram, which is past what the maps hold and so is the
        // count the pass's own argument carries.
        let held = 1 + 2 * BLOCKS * crossed;
        assert!(
            error.contains(&held.to_string()),
            "the refusal names the count the pass had reached: {error}"
        );
    }

    /// The bound on the read path, in the publishing walk: the fourth call site,
    /// and the one the review's follow-up found no test for.
    ///
    /// It is reachable, and only through the naming pass's own last
    /// registration. [`Tokens::room`] is asked at the top of every survey
    /// datagram and not again after the sort, so the maps can stand at the bound
    /// exactly when the survey ends and the ids the sort then hands out — the two
    /// of a surveyed object, and the parent, sound and owner its blocks name —
    /// carry them past it. That is the one datagram's overshoot the bound's row
    /// describes, and it is why the publishing walk asks the bound at all rather
    /// than trusting the pass that ran before it.
    ///
    /// The capture is built to land on that edge. Kill packets fill the maps to
    /// the bound and not one id past it, one object block then holds the two ids
    /// the maps do not carry, and the survey's own last check sees the bound
    /// rather than an id over it. The refusal therefore names the maps' whole with
    /// nothing held, which is what tells the four call sites apart: a refusal
    /// from the survey of the same capture names the same total with two held.
    ///
    /// Dropping this call site reddens the test, measured, and not on the count:
    /// the maps then reach 100002 and nothing refuses, [`select`] reads to the end
    /// and fails on the packet list — "the run sent 1 of the module's six
    /// packets, [397]" — because the tape carries no more of the module than the
    /// `397` that opens the window. That is the same shape
    /// [`the_avatar_walk_refuses_past_the_token_bound`] records of its own call
    /// site, and it is a witness of the check all the same: the refusal the test
    /// asserts is the only thing standing between this capture and a run to
    /// completion.
    #[test]
    fn the_publishing_walk_refuses_past_the_token_bound() {
        // A kill block is four bytes, so 255 stay under MAX_DATAGRAM, and the
        // assert below keeps that true if the template ever moves.
        const BLOCKS: usize = 255;
        fn kills(from: u32, count: usize) -> KillObject {
            KillObject {
                object_data: (0..count)
                    .map(|index| kill_object::ObjectData {
                        id: from + index as u32,
                    })
                    .collect(),
                omitted_trailing_blocks: 0,
            }
        }
        let ids = ids(1);
        let mut tape = Tape::new(1);
        // 397 opens the window and registers exactly one id, the item's; the
        // agent id is the harness owner's, which the alias keeps out of the maps.
        tape.send(&DetachAttachmentIntoInv {
            object_data: detach_attachment_into_inv::ObjectData {
                agent_id: ids.owner,
                item_id: ids.item,
            },
        });
        // The kills that bring the maps to the bound and stop: 392 whole packets
        // and then 39, which with the item's is 100000 and not one more.
        let whole = (MAX_TOKENS - 1) / BLOCKS;
        for packet in 0..whole {
            tape.recv(&kills(0x5d00_0000 + (packet * BLOCKS) as u32, BLOCKS));
        }
        tape.recv(&kills(
            0x5d00_0000 + (whole * BLOCKS) as u32,
            MAX_TOKENS - 1 - whole * BLOCKS,
        ));
        // One surveyed object, with a fresh local id and a fresh uuid and no
        // parent, sound or owner but the harness account's, so the sort hands out
        // exactly the two and the count below is the whole of it.
        let mut block = prim(&ids, 0x5e00_0000, Uuid::from_u128(0x5eu128 << 120 | 1), 9);
        block.parent_id = 0;
        block.sound = Uuid::nil();
        tape.recv(&update(&ids, vec![block]));
        assert!(
            tape.records
                .iter()
                .all(|record| record.bytes.len() <= ferroan_protocol::packet::MAX_DATAGRAM),
            "a synthetic datagram past MAX_DATAGRAM would be skipped by the walk"
        );
        let error = select(&tape.records).expect_err("past the bound the read is refused");
        assert!(error.contains(ferroan_diag::LIVE_ATTACH_TOKENS), "{error}");
        assert!(
            error.contains(&(MAX_TOKENS + 2).to_string()),
            "the refusal names the maps' whole after the sort handed out the object's two ids: \
             {error}"
        );
        assert!(
            error.contains("holds 0 more"),
            "the publishing walk holds nothing unnamed, which is what tells this call site from \
             the survey's: {error}"
        );
    }

    /// A name value that carries the block's own uuid is a different fact from one
    /// that carries an item nothing names, and the ranking has to keep the two
    /// apart.
    ///
    /// The review's construction at the field level: two otherwise identical worn
    /// roots, the first naming itself and the second an inventory item no packet
    /// announces. Both uuids are unnamed when the survey digests them, because the
    /// naming pass registers an object's own uuid only after it has sorted, so a
    /// single mask value gave the two blocks one digest and the tie went to the
    /// arrival order.
    ///
    /// The first assertions are the liveness ones and they are the reason the rest
    /// can be read as a witness rather than as a green: the two blocks differ in
    /// nothing but the object's own local id, its own uuid and the name value that
    /// carries one of them, so the tie the unfixed head made was the name value's
    /// and not an accident of some other field. On that head the `assert_ne!` below
    /// is the one that fails and these hold; here they hold and the `assert_ne!`
    /// holds with them.
    #[test]
    fn a_root_that_names_itself_and_a_root_that_names_an_unnamed_item_do_not_tie() {
        let ids = ids(1);
        // The region data the survey digests under: the walk's masked copy, so the
        // handle and the dilation are out of both.
        let region = object_update::RegionData {
            region_handle: 0,
            time_dilation: u16::MAX,
        };
        let tokens = Tokens::default();
        let mut first = prim_named(
            &ids,
            ids.selfref[0].local,
            ids.selfref[0].uuid,
            0x50,
            ids.selfref[0].uuid,
        );
        first.parent_id = 0;
        let mut second = prim_named(
            &ids,
            ids.selfref[1].local,
            ids.selfref[1].uuid,
            0x50,
            ids.unannounced_item,
        );
        second.parent_id = 0;
        assert_ne!(first.id, second.id, "the two roots are one object");
        assert_ne!(
            first.full_id, second.full_id,
            "the two roots are one object"
        );
        assert_ne!(
            first.name_value, second.name_value,
            "the two roots carry one name value, so the construction placed nothing"
        );
        let mut left = first.clone();
        let mut right = second.clone();
        left.id = 0;
        right.id = 0;
        left.full_id = Uuid::nil();
        right.full_id = Uuid::nil();
        left.name_value = Vec::new();
        right.name_value = Vec::new();
        assert_eq!(
            left, right,
            "the two blocks differ in something other than the object's own local id, its own \
             uuid and the name value, so the tie this test closes is not the one the review found"
        );
        let masked = |block: &object_update::ObjectData| {
            String::from_utf8_lossy(
                &ObjectUpdate::decode(&masked_block(block, &region, &tokens, owner()))
                    .expect("a masked block decodes")
                    .object_data[0]
                    .name_value,
            )
            .to_string()
        };
        let self_named = masked(&first);
        let unnamed = masked(&second);
        assert_ne!(
            self_named, unnamed,
            "the two roots mask to one name value, so the tie goes to the arrival order"
        );
        assert!(
            !self_named.contains(&ids.selfref[0].uuid.hyphenated().to_string()),
            "the ranking's input still carries a uuid the run drew: {self_named:?}"
        );
        assert!(
            !unnamed.contains(&ids.unannounced_item.hyphenated().to_string()),
            "the ranking's input still carries a uuid the run drew: {unnamed:?}"
        );
    }

    /// The two values the ranking gives the two unnamed forms, and the width they
    /// share.
    ///
    /// [`a_root_that_names_itself_and_a_root_that_names_an_unnamed_item_do_not_tie`]
    /// holds that the two forms do not collapse to one string; this holds *which*
    /// two strings they are, because the fix is not "distinguish them" but
    /// "distinguish them with a value that is fixed, that is not the raw uuid and
    /// that is not the token the block may publish under". [`SELF_UUID`] is spliced
    /// over a run [`uuid_run`] found at [`UNNAMED_UUID`]'s width, so a value wider
    /// than that would push every byte after it along the name value and move the
    /// digest with the push.
    #[test]
    fn the_two_unnamed_forms_leave_the_ranking_two_fixed_values() {
        let ids = ids(1);
        let region = object_update::RegionData {
            region_handle: 0,
            time_dilation: u16::MAX,
        };
        let tokens = Tokens::default();
        let mut first = prim_named(
            &ids,
            ids.selfref[0].local,
            ids.selfref[0].uuid,
            0x50,
            ids.selfref[0].uuid,
        );
        first.parent_id = 0;
        let mut second = prim_named(
            &ids,
            ids.selfref[1].local,
            ids.selfref[1].uuid,
            0x50,
            ids.unannounced_item,
        );
        second.parent_id = 0;
        let masked = |block: &object_update::ObjectData| {
            String::from_utf8_lossy(
                &ObjectUpdate::decode(&masked_block(block, &region, &tokens, owner()))
                    .expect("a masked block decodes")
                    .object_data[0]
                    .name_value,
            )
            .to_string()
        };
        assert!(
            masked(&first).contains(SELF_UUID),
            "a root that names itself does not leave the ranking's own-uuid value: {:?}",
            masked(&first)
        );
        assert!(
            masked(&second).contains(UNNAMED_UUID),
            "an item no packet names does not leave the one stable value: {:?}",
            masked(&second)
        );
        assert_eq!(
            UNNAMED_UUID.len(),
            36,
            "a uuid's hyphenated form is thirty-six bytes"
        );
        assert_eq!(
            UNNAMED_UUID.len(),
            SELF_UUID.len(),
            "the two mask values are not one width, and the splice shifts the name value"
        );
    }

    /// Reversing two worn roots, one of which names itself, does not move a name.
    ///
    /// The review's construction of 29 December: two attachment roots in one type
    /// `12` packet, otherwise identical, the first carrying the pin's
    /// `FromItemID.IsZero()` form at `LLClientView.cs` 7685 and the second an
    /// inventory item that appears only in its name value at 7687. Each root has
    /// exactly one update with identical contents in both runs, so the only thing
    /// the two runs differ in is the order the batcher sent them.
    ///
    /// The reversal is the finding and the sweep is the guard: under either
    /// placement the window sends the same two blocks in the same order at every
    /// seed, so a tie between the two roots resolves the same way at every seed
    /// and the cross-seed half stays green on a comparator that never broke the
    /// tie. It is kept because a construction that placed nothing is green on both
    /// halves, and the two together are what say the tie was between these two
    /// roots.
    ///
    /// The third half is the one the review asked for besides the equality: the two
    /// name-value forms stay distinguishable in the **published** body, read out
    /// of the datagram the run carried and not out of a re-decode of it. A fix
    /// that erased the difference would compare green here too.
    #[test]
    fn reversing_two_roots_of_which_one_names_itself_does_not_move_a_name() {
        let forward = Knobs {
            placement: Placement::SelfReference,
            ..Knobs::default()
        };
        let reversed = Knobs {
            placement: Placement::SelfReferenceReversed,
            ..Knobs::default()
        };
        assert_ne!(
            tape(forward, 1),
            tape(reversed, 1),
            "the two tapes are the same bytes, so the construction placed nothing"
        );
        let first = read_of(forward, 1);
        for seed in 1..=SEEDS {
            assert_eq!(
                read_of(forward, seed),
                first,
                "seed {seed}: a root's own uuid is drawn per run, so a document that moves with \
                 the seed carries one"
            );
            assert_eq!(
                read_of(reversed, seed),
                first,
                "seed {seed}: reversing two otherwise identical worn roots moved the comparison \
                 document on a run that sent every byte of both"
            );
        }

        let ids = ids(1);
        let records = tape(forward, 1);
        let mut walk = Walk {
            tokens: Tokens::default(),
            owner: owner(),
        };
        walk.avatar_locals(&records)
            .expect("the walk reads the capture");
        let window = super::window(&records);
        walk.name(&records, &window)
            .expect("the naming pass reads the capture");
        assert!(
            !walk.tokens.uuids.contains_key(&ids.unannounced_item),
            "the window names the item, so this is not the construction the finding is about"
        );
        let found = records
            .iter()
            .filter(|record| record.kind == Kind::UdpOut)
            .filter_map(|record| {
                parse_packet(&record.bytes)
                    .ok()
                    .map(|packet| (record, packet))
            })
            .find(|(_, packet)| {
                packet.id == ObjectUpdate::ID
                    && packet.decode::<ObjectUpdate>().is_ok_and(|update| {
                        update
                            .object_data
                            .iter()
                            .any(|block| block.id == ids.selfref[0].local)
                    })
            })
            .expect("the run carried the datagram holding the two roots");
        let published = walk
            .received(&found.1, found.0)
            .expect("an object update is read");
        assert_eq!(
            published.len(),
            2,
            "the two roots are two blocks of one datagram and both are published"
        );
        // Keyed by the token the block's own uuid publishes under, so neither body
        // is identified by the order the walk returned them in — which is the very
        // thing under test.
        let mut bodies: BTreeMap<Uuid, String> = BTreeMap::new();
        for entry in &published {
            let body = ObjectUpdate::decode(&entry.body).expect("a published body decodes");
            let block = &body.object_data[0];
            bodies.insert(
                block.full_id,
                String::from_utf8_lossy(&block.name_value).to_string(),
            );
        }
        assert_eq!(bodies.len(), 2, "the two roots published two bodies");
        let self_token = *walk
            .tokens
            .uuids
            .get(&ids.selfref[0].uuid)
            .expect("the naming pass named the root that carries its own uuid");
        let item_token = *walk
            .tokens
            .uuids
            .get(&ids.selfref[1].uuid)
            .expect("the naming pass named the second root");
        let self_named = bodies
            .get(&self_token)
            .expect("the root that names itself published a body");
        let unnamed = bodies
            .get(&item_token)
            .expect("the root whose item no packet names published a body");
        // `LLClientView.cs` 7685's arm: a root whose `FromItemID` is zero names
        // itself, and the body carries that uuid as the token its own uuid
        // publishes under. That is the relationship the ranking's mask has to
        // preserve rather than erase.
        assert!(
            self_named.contains(&self_token.hyphenated().to_string()),
            "the root that names itself does not publish its own token in the name value: \
             {self_named:?}"
        );
        assert!(
            !self_named.contains(UNNAMED_UUID),
            "the root that names itself published the unnamed value, so the ranking's mask \
             reached the body and not only the digest: {self_named:?}"
        );
        assert!(
            !self_named.contains(&ids.selfref[0].uuid.hyphenated().to_string()),
            "the published name value still carries the uuid the run drew: {self_named:?}"
        );
        // `LLClientView.cs` 7687's arm: an item no packet names leaves as the one
        // stable value, in the body as it does in the digest, and the two forms are
        // two different strings.
        assert!(
            unnamed.contains(UNNAMED_UUID),
            "the root whose item no packet names does not publish the masked one: {unnamed:?}"
        );
        assert!(
            !unnamed.contains(&ids.unannounced_item.hyphenated().to_string()),
            "the published name value still carries the uuid the run drew: {unnamed:?}"
        );
        assert_ne!(
            self_named, unnamed,
            "the two name-value forms are one string in the body, so the fix collapsed the \
             difference the ranking now keeps"
        );
    }
}
