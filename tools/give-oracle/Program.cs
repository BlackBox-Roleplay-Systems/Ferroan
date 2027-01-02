// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

using System.Globalization;
// Q941: the two the writer harness binds, which the SDK's implicit set does not
// carry, and the one `GetUninitializedObject` lives in.
using System.Net;
using System.Net.Sockets;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Framework.Servers.HttpServer;
using OpenSim.Region.ClientStack.LindenCaps;
// Q941: `LLClientView`, `LLUDPServer`, `LLUDPClient` and `ThrottleRates`, the four
// the writer harness reaches. See `GiveOracle.csproj`.
using OpenSim.Region.ClientStack.LindenUDP;
using OpenSim.Region.CoreModules.Avatar.Inventory.Transfer;
using OpenSim.Region.CoreModules.Framework.InventoryAccess;
using OpenSim.Region.CoreModules.World.Permissions;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Services.Connectors;
using OpenSim.Services.Interfaces;
using Caps = OpenSim.Framework.Capabilities.Caps;
using Mask = OpenSim.Framework.PermissionMask;
// `System.Globalization` comes in with `CategorySend`'s strict integer parses, and it
// carries a `RegionInfo` of its own, which is the scene's and not the culture's.
using RegionInfo = OpenSim.Framework.RegionInfo;

namespace Ferroan.GiveOracle;

/// <summary>
/// Observes what the pinned <c>InventoryTransferModule</c> does with an
/// <c>InventoryOffered</c> instant message whose recipient is in the region
/// (Q625, P5.32): the refusal alerts, the copy <c>Scene.GiveInventoryItem</c>
/// writes and the masks it propagates, the deletion of a no-copy source, the
/// bulk inventory update the recipient's viewer is sent, and the rewritten
/// instant message.
///
/// The module, the scene, <c>GiveInventoryItem</c>, <c>AddInventoryItem</c>,
/// the instant-message construction, the event queue and its element builder
/// are the pinned ones. The inventory service, the message transfer module,
/// the two viewers and the presence's account lookup are recording fakes; an
/// unstubbed method fails the run.
///
/// A case with <see cref="Case.Present"/> registers a real
/// <c>ScenePresence</c> for the recipient through the scene graph's own
/// creation method, so <c>scene.GetScenePresence</c> answers it and the
/// module's local branch runs: its viewer collects
/// <c>SendBulkUpdateInventory</c> and <c>SendInstantMessage</c>. A case
/// without one takes the module's off-region branch, and the
/// <c>IMessageTransferModule</c> fake records the same
/// <c>GridInstantMessage</c> the local branch would have handed the viewer.
///
/// The copy id and the bulk update's transaction id are <c>UUID.Random()</c>,
/// so the recorded element, bucket and session carry the placeholders
/// <c>«id»</c>, <c>«transaction»</c> and <c>«crc»</c> where those values sit;
/// the <c>uuid</c> block pins the byte layout they are built from with fixed
/// inputs.
/// </summary>
static class Program
{
    static readonly UUID Sender = new("00000000-0000-4000-8000-000000000001");
    static readonly UUID Recipient = new("00000000-0000-4000-8000-000000000002");
    static readonly UUID Other = new("00000000-0000-4000-8000-000000000003");
    static readonly UUID Creator = new("00000000-0000-4000-8000-000000000004");
    static readonly UUID SourceItem = new("00000000-0000-4000-8000-000000000040");
    static readonly UUID SourceAsset = new("00000000-0000-4000-8000-000000000041");
    static readonly UUID ObjectFolder = new("00000000-0000-4000-8000-000000000010");
    static readonly UUID RootFolder = new("00000000-0000-4000-8000-000000000012");
    static readonly UUID RegionId = new("00000000-0000-4000-8000-000000000060");
    static readonly UUID FixedId = new("00000000-0000-4000-8000-000000000077");
    static readonly Vector3 Position = new(120, 130, 25);
    const uint FullPerm = (uint)Mask.AllEffective;
    const uint NoCopy = (uint)(Mask.Move | Mask.Modify | Mask.Transfer | Mask.Export);
    const uint EstateId = 4242;
    const int FixedDate = 1_700_000_000;

    // Q626 (P5.33) folder give: the sender's folder tree and the fixed ids of
    // its items, which the multi-id bucket names. None collides with the item
    // path's ids above or the walk's sentinels below.
    static readonly UUID GivenFolder = new("00000000-0000-4000-8000-000000000080");
    static readonly UUID GivenFolderChild = new("00000000-0000-4000-8000-000000000081");
    static readonly UUID FolderItemA = new("00000000-0000-4000-8000-000000000082");
    static readonly UUID FolderItemB = new("00000000-0000-4000-8000-000000000083");
    static readonly UUID FolderItemC = new("00000000-0000-4000-8000-000000000084");
    static readonly UUID FolderAsset = new("00000000-0000-4000-8000-000000000085");

    /// <summary>
    /// The sentinels the folder copies' <c>UUID.Random()</c> ids are replaced
    /// with, so the walk's recorded packets are the same on every run. The pin
    /// draws the copy ids (Scene.Inventory.cs 1557) and the walk's transaction
    /// (LLClientView.cs 2696), so neither survives a second run; the rig maps
    /// each folder copy and item copy to a fixed sentinel in the order the give
    /// creates them, and the transaction to a fixed value. The Rust replay reads
    /// these back out of the recording rather than re-deriving them, so the
    /// scheme is a recording convention and not a second source of truth.
    /// </summary>
    static UUID FolderSentinel(int index) => new($"00000000-0000-4000-8000-0000000F{index:D4}");
    static UUID ItemSentinel(int index) => new($"00000000-0000-4000-8000-0000000E{index:D4}");
    static readonly UUID WalkTransaction = new("00000000-0000-4000-8000-000000000900");

    /// <summary>One offer: the packet's bucket and the inventory behind it.</summary>
    record Case(
        string Name,
        bool Present = true,
        bool SelfRecipient = false,
        bool Propagate = true,
        bool Bypass = false,
        byte BucketType = (byte)AssetType.Object,
        int BucketLength = 17,
        bool ZeroItemId = false,
        int ItemType = (int)AssetType.Object,
        int ItemInvType = (int)InventoryType.Object,
        uint ItemCurrent = FullPerm,
        uint ItemBase = FullPerm,
        uint ItemNext = (uint)(Mask.Move | Mask.Transfer),
        uint ItemEveryone = 0,
        uint ItemGroup = 0,
        uint ItemFlags = 0,
        bool OwnedByOther = false,
        bool MissingItem = false,
        bool NoFolderForType = false,
        bool NoRootFolder = false,
        bool AddItemFails = false,
        string ItemName = "Given Item",
        string ItemDescription = "a description",
        int SalePrice = 0,
        byte SaleType = 0,
        // Q626 (P5.33): the folder branch (InventoryTransferModule.cs 178-215)
        // and the scene's GiveInventoryFolder (Scene.Inventory.cs 1470-1590).
        bool GiveFolder = false,
        int FolderType = (int)FolderType.Object,
        string FolderName = "Given Folder",
        int FolderVersion = 1,
        bool MissingFolder = false,
        bool ZeroFolderId = false,
        bool SingleIdBucket = false,
        bool TrailingPartialBucket = false,
        bool FolderChild = false,
        bool ChildDeniedType = false,
        bool TopItemNoTransfer = false,
        bool NoRecipientRoot = false,
        // Q666 (P5.35): the off-region branch (InventoryTransferModule.cs
        // 260-271) hands the stored copy's message to `IMessageTransferModule`
        // and alerts the giver when its callback answers false (268). The rig's
        // fake always answered true, so that arm had never been recorded; this
        // flag is what the two off-region cases below set to make it observable.
        // It stands in for the real module's own answer, which is
        // `HandleUndeliverableMessage` (MessageTransferModule.cs 185-205) when
        // no presence, child agent or hypergrid region can take the message.
        bool TransferFails = false);

    static readonly Case[] Cases =
    [
        // The plain give: a copyable object to a recipient in the region.
        new("given-plain"),
        // A no-copy source is removed after the copy is stored, and kept when
        // the transfer permission is missing or permissions are bypassed.
        new("given-no-copy") { ItemCurrent = NoCopy },
        new("given-no-copy-bypass", Bypass: true) { ItemCurrent = NoCopy | (uint)Mask.Transfer },
        new("given-no-transfer-bypass", Bypass: true) { ItemCurrent = NoCopy },
        new("given-no-transfer") { ItemCurrent = NoCopy & ~(uint)Mask.Transfer },
        // The refusals of GiveInventoryItem and of the module's own guards.
        new("given-missing-item") { MissingItem = true },
        new("given-link") { ItemType = (int)AssetType.Link },
        // 1226 compares the item's own int against the enum's with no cast of
        // the item's value, so a type outside AssetType's -2..59 is copied and
        // not refused. 280 has 24 in its low byte, which is what narrowing the
        // int to a sbyte before comparing would have refused; the element's Type
        // at 501 and the folder type at 1401 still carry the cast.
        new("given-out-of-range-type") { ItemType = 280 },
        // 255 is outside AssetType's -2..59 like 280, but its low byte has the
        // high bit set, so narrowing the service's unvalidated int to a sbyte
        // before the element writes it gives -1 and not 24. 280's low byte is
        // 24, which is why it cannot show the difference between the two
        // narrowings. A port that wrote the element's Type unsigned still
        // answers 24 for 280 and differs only here, where the signed narrowing
        // gives -1 and the unsigned one gives 255. A port that skipped the cast
        // altogether differs at both, writing 280 for 280 as well, and the
        // pre-existing given-out-of-range-type already kills that one; this
        // case is what the unsigned mutant is measured against.
        // The comment over integer_element used to claim a negative was
        // unreachable on this path; this case is what makes that claim checkable.
        new("given-negative-type") { ItemType = 255 },
        new("given-owner-mismatch") { OwnedByOther = true },
        new("given-zero-item-id") { ZeroItemId = true },
        new("given-no-folder") { NoFolderForType = true, NoRootFolder = true },
        new("bucket-short") { BucketLength = 16 },
        new("bucket-empty") { BucketLength = 0 },
        new("bucket-link") { BucketType = (byte)AssetType.Link },
        new("bucket-link-folder") { BucketType = (byte)AssetType.LinkFolder },
        // The next-owner masks of 1270-1396: folded, legacy, locked, no
        // propagation, a give to oneself, and a non-object inventory type.
        new("masks-folded")
        {
            ItemBase = FullPerm | (uint)(Mask.FoldedCopy | Mask.FoldedTransfer),
            ItemNext = (uint)(Mask.Move | Mask.Copy | Mask.Transfer),
            ItemEveryone = (uint)Mask.Copy,
        },
        // 1339 reads the folded bits off `CurrentPermissions`, so `masks-folded`
        // above — folded bits on `ItemBase` — never enters the branch at 1340.
        // These two put them on an object's `ItemCurrent`: one with `Modify`, so
        // `isRootMod` holds at 1344 and 1356-1360 puts the mod back on both
        // masks, and one without, so it does not. Both carry `Modify` in
        // `ItemNext` as well, because 1364's `ownerPerms &= nextPerms` and 1365's
        // base one would otherwise clear the bit the restore at 1358-1359 just
        // set and the sub-branch would be unobservable in either direction.
        new("masks-folded-current")
        {
            ItemCurrent = FullPerm | (uint)(Mask.FoldedCopy | Mask.FoldedTransfer),
            ItemNext = (uint)(Mask.Move | Mask.Copy | Mask.Transfer | Mask.Modify),
            ItemEveryone = (uint)Mask.Copy,
        },
        new("masks-folded-current-no-mod")
        {
            ItemCurrent = (FullPerm & ~(uint)Mask.Modify)
                          | (uint)(Mask.FoldedCopy | Mask.FoldedTransfer),
            ItemNext = (uint)(Mask.Move | Mask.Copy | Mask.Transfer | Mask.Modify),
            ItemEveryone = (uint)Mask.Copy,
        },
        new("masks-legacy") { ItemNext = (uint)(Mask.Move | Mask.Modify) },
        new("masks-locked") { ItemNext = 0, ItemEveryone = (uint)Mask.Copy, ItemGroup = (uint)Mask.Move },
        new("masks-no-propagate") { Propagate = false },
        new("masks-self") { SelfRecipient = true },
        new("masks-notecard") { ItemType = (int)AssetType.Notecard, ItemInvType = (int)InventoryType.Notecard },
        new("masks-overwrite-flags") { ItemFlags = (uint)InventoryItemFlags.ObjectOverwriteEveryone },
        // The five overwrite options and the flags beside them. 1376 clears
        // exactly ObjectOverwriteBase..NextOwner (0x1f0000); a mask one bit
        // wider also drops ObjectHasMultipleItems (0x200000), which this case
        // sets alongside ObjectOverwriteBase so the recording tells the two
        // apart. The element's own Flags field then masks the slam bit out
        // (503) and keeps bit 21, so both halves are observable.
        new("masks-flag-keep")
        {
            ItemFlags = (uint)(InventoryItemFlags.ObjectHasMultipleItems
                | InventoryItemFlags.ObjectOverwriteBase),
        },
        // The folder the copy lands in, the failed store, and the sale fields.
        new("folder-by-root") { NoFolderForType = true },
        new("folder-add-fails") { AddItemFails = true },
        // The failed store over a no-copy source: the pin discards
        // `AddInventoryItem`'s answer (Scene.Inventory.cs 1431) and removes the
        // source anyway (1433-1440), so the sender's item is deleted, the
        // recipient holds no copy, and the bulk update and the offer still name
        // an id that was never stored. TB341 records it; this case is the
        // recording's evidence for it.
        new("folder-add-fails-no-copy") { AddItemFails = true, ItemCurrent = NoCopy },
        new("given-sale") { SalePrice = 75, SaleType = 2 },
        // The recipient outside the region: the off-region branch.
        new("recipient-absent") { Present = false },
        // Q666: the same branch as `recipient-absent` above, with the transfer
        // module answering false instead of true — which is what
        // `HandleUndeliverableMessage` (MessageTransferModule.cs 185-205)
        // answers when no presence, child agent or hypergrid region can take the
        // message. The two cases are the callback's two answers over one branch,
        // and the pair is what pins 268: the case above records no alert and this
        // one records it. The callback at 265-269 then alerts the giver at
        // 268. The copy is already stored (230), so the alert says the inventory
        // has been saved and the recording shows it: `transferred` carries the
        // rewritten bucket and the copy's session id, and `alerts` carries the
        // `AlertMessage` text, which is not the `/`-prefixed `AgentAlertMessage`
        // the refusals above use (LLClientView.cs 3186-3223 against 3232-3240).
        new("recipient-absent-send-fails") { Present = false, TransferFails = true },
        // The text the bulk update's osUTF8 holders cut (477-478): 255 bytes
        // of UTF-8 on a character boundary, and no terminator.
        new("given-long-name") { ItemName = new string('n', 300), ItemDescription = new string('d', 300) },
        new("given-wide-name")
        {
            ItemName = string.Concat(Enumerable.Repeat("é", 200)),
            ItemDescription = string.Concat(Enumerable.Repeat("￿", 200)),
        },
        // A cut that lands inside a character, with a narrower one after the
        // character that does not fit. Stopping at the first character that
        // does not fit leaves 254 bytes (127 two-byte characters); carrying on
        // to find one that does fit leaves 255. The recording says which the
        // holder does, and the name's length alone cannot: a uniform-width name
        // of either width lands on the boundary.
        new("given-mixed-name")
        {
            ItemName = string.Concat(Enumerable.Repeat("é", 127))
                + "￿"
                + new string('a', 200),
        },
        // The element's text is escaped by the encoder, not appended raw: this
        // case carries the markup characters and says which ones the writer
        // replaces.
        new("given-xml-text") { ItemName = "a & b <c> \"d\"", ItemDescription = "e && f" },
        // The rest of the writer's table: the apostrophe, the three whitespace
        // characters XML recognises, a control character and a CDATA end.
        new("given-escape-text")
        {
            ItemName = "a'b\tc\nd\re\u0001f]]>g",
            ItemDescription = "h'i",
        },

        // Q626 (P5.33): the folder give. The sender's folder holds two items and
        // a child folder that holds one; the multi-id bucket names both top
        // items, so the top's are given through the item path (1567-1580) and
        // the child's through the recursion (1508-1514), and the copies are
        // walked (211-214).
        new("folder-plain") { GiveFolder = true, FolderChild = true },
        // The 17-byte bucket: `ids` holds the folder alone (187-188), so the
        // top's items are not named and not given, while the child's are — the
        // 5 argument recursion gives every item below it with no filter.
        new("folder-single-id") { GiveFolder = true, SingleIdBucket = true, FolderChild = true },
        // 190-195: a 20-byte bucket's trailing partial chunk is refused by the
        // gate (`Length >= 34 && Length % 17 == 0`), so `ids` holds the folder
        // alone and the top's items are not given.
        new("folder-bucket-tail") { GiveFolder = true, TrailingPartialBucket = true, FolderChild = true },
        // 181-185: a zero folder id is the module's refusal, before any read.
        new("folder-zero-id") { GiveFolder = true, ZeroFolderId = true },
        // 1474/1529: a folder the service does not have is the same refusal.
        new("folder-missing") { GiveFolder = true, MissingFolder = true },
        // 1546-1553: no root for the recipient is the same refusal.
        new("folder-no-root") { GiveFolder = true, NoRecipientRoot = true },
        // 1539-1543 / 1481-1485: the seven system folder types are refused.
        new("folder-deny-trash") { GiveFolder = true, FolderType = (int)FolderType.Trash },
        new("folder-deny-lost-and-found") { GiveFolder = true, FolderType = (int)FolderType.LostAndFound },
        new("folder-deny-current-outfit") { GiveFolder = true, FolderType = (int)FolderType.CurrentOutfit },
        new("folder-deny-inbox") { GiveFolder = true, FolderType = (int)FolderType.Inbox },
        new("folder-deny-outbox") { GiveFolder = true, FolderType = (int)FolderType.Outbox },
        new("folder-deny-suitcase") { GiveFolder = true, FolderType = (int)FolderType.Suitcase },
        new("folder-deny-root") { GiveFolder = true, FolderType = (int)FolderType.Root },
        // 1481-1485: a child of a refused type is the recursion's logged null
        // return — skipped, its copy not made, but the give goes on.
        new("folder-child-denied") { GiveFolder = true, FolderChild = true, ChildDeniedType = true },
        // 1578: an item the give refuses is the per-item alert; the folder is
        // still created, still walked and still messaged.
        new("folder-item-refused") { GiveFolder = true, TopItemNoTransfer = true, FolderChild = true },
        // 211-214 / 254: the recipient outside the region gets no walk and the
        // message goes to the transfer module.
        new("folder-absent") { GiveFolder = true, Present = false, FolderChild = true },
        // Q666: the folder branch's off-region send failing. The copy is the new
        // folder (208-209), so the alert's "inventory has been saved" names a
        // folder and its walked items rather than one item, and the recorded
        // `transferred` bucket carries the folder's id at offset 1 with the
        // folder's asset type byte (250-252) — the same rewrite the item branch
        // makes, over a different copy.
        new("folder-absent-send-fails")
        {
            GiveFolder = true,
            Present = false,
            FolderChild = true,
            TransferFails = true,
        },
    ];

    // Q665 (P5.34): the accept and decline arms (InventoryTransferModule.cs
    // 274-401). The acceptor is the Recipient — the offer's recipient, whose
    // inventory holds the copy — and the giver is the Sender, who the forward
    // is addressed to. The copy, the Trash folder and the task accept's
    // destination folder carry fixed ids clear of every id above and of the
    // walk's sentinels.
    static readonly UUID Copy = new("00000000-0000-4000-8000-0000000000a0");
    static readonly UUID TrashFolder = new("00000000-0000-4000-8000-0000000000a1");
    static readonly UUID DestFolder = new("00000000-0000-4000-8000-0000000000a2");
    /// A decline or an accept's bucket: forwarded to the giver unchanged (392),
    /// so the recording proves the forward carries the packet's own bucket and
    /// not a rewrite. Three bytes, clear of the task accept's sixteen.
    static readonly byte[] PlainBucket = [0x06, 0xAA, 0xBB];

    /// <summary>One accept or decline: the dialog, the copy's state, and the
    /// inventory behind it.</summary>
    record ResponseCase(
        string Name,
        byte Dialog = (byte)InstantMessageDialog.InventoryDeclined,
        /// Whether the giver — the forward's address (283, 392) — is a presence
        /// in the region. False takes the module's off-region branch.
        bool GiverPresent = true,
        /// The copy the session id names is a folder, so `GetItem` misses and
        /// the folder branch runs (375, 329).
        bool CopyIsFolder = false,
        /// Neither `GetItem` nor `GetFolder` finds the copy: nothing moves.
        bool MissingCopy = false,
        /// The copy already sits in the destination, so the item branch's move
        /// and create-update are skipped (364, 318) while the folder branch's
        /// walk still runs (384, 339).
        bool AlreadyInPlace = false,
        /// `GetFolderForType(agentID, Trash)` answers null (348-353).
        bool MissingTrash = false,
        /// `im.imSessionID` is the zero uuid (355-359, 312-313, 276-278).
        bool ZeroSession = false,
        /// The task accept's destination folder is absent (306-309).
        bool MissingDestination = false,
        /// The task accept's bucket names the zero destination (300-301).
        bool ZeroDestination = false,
        /// The task accept's bucket is shorter than sixteen bytes (296-297).
        bool ShortBucket = false,
        /// The copy is owned by someone other than the acceptor, so the move's
        /// principal — `item.Owner` for an item (370, 324), `folder.Owner` for
        /// a folder (371) — reads back as the copy's own and not the acceptor's.
        bool CopyOwnedByOther = false);

    static readonly ResponseCase[] Responses =
    [
        // The user decline of an item: the trash read, the copy, the move under
        // the trash, the create-update, and the forward to the giver.
        new("decline-item"),
        // The accept: the forward and nothing else — no service call, no move,
        // the copy left where the offer put it (274-291).
        new("accept-item") { Dialog = (byte)InstantMessageDialog.InventoryAccepted },
        // The task decline: the same trash move, and no forward (387's test is
        // false, so the arm ends after the move).
        new("task-decline-item") { Dialog = (byte)InstantMessageDialog.TaskInventoryDeclined },
        // The task accept: the destination read, the copy, the move under the
        // destination, the create-update, and no forward.
        new("task-accept-item") { Dialog = (byte)InstantMessageDialog.TaskInventoryAccepted },
        // The folder branches: the item read misses, the folder read finds the
        // copy, the folder moves under its own owner, and the bulk walk runs
        // with the folder's own id as the transaction.
        new("decline-folder") { CopyIsFolder = true },
        new("task-accept-folder")
        {
            Dialog = (byte)InstantMessageDialog.TaskInventoryAccepted,
            CopyIsFolder = true,
        },
        // The refusals. A missing trash alerts first even with a zero session,
        // because the trash read (348) comes before the session check (355).
        new("decline-no-trash") { MissingTrash = true },
        new("decline-zero-session") { ZeroSession = true },
        new("decline-no-trash-zero-session") { MissingTrash = true, ZeroSession = true },
        new("accept-zero-session")
        {
            Dialog = (byte)InstantMessageDialog.InventoryAccepted,
            ZeroSession = true,
        },
        // The copy already in the destination: the item branch moves nothing
        // and sends nothing, and a user decline still forwards (387).
        new("decline-item-already-in-trash") { AlreadyInPlace = true },
        new("task-accept-item-already-in-destination")
        {
            Dialog = (byte)InstantMessageDialog.TaskInventoryAccepted,
            AlreadyInPlace = true,
        },
        // The folder already in the destination: no move, but the walk runs.
        new("decline-folder-already-in-trash") { CopyIsFolder = true, AlreadyInPlace = true },
        // A copy neither read finds: nothing moves, and a user decline still
        // forwards.
        new("decline-item-missing") { MissingCopy = true },
        // The task accept's silent returns: a missing destination (308) and a
        // zero session (313), each before the other read.
        new("task-accept-missing-destination")
        {
            Dialog = (byte)InstantMessageDialog.TaskInventoryAccepted,
            MissingDestination = true,
        },
        new("task-accept-zero-session")
        {
            Dialog = (byte)InstantMessageDialog.TaskInventoryAccepted,
            ZeroSession = true,
        },
        new("task-accept-short-bucket")
        {
            Dialog = (byte)InstantMessageDialog.TaskInventoryAccepted,
            ShortBucket = true,
        },
        new("task-accept-zero-destination")
        {
            Dialog = (byte)InstantMessageDialog.TaskInventoryAccepted,
            ZeroDestination = true,
        },
        // The off-region giver: the move still happens, and the forward goes to
        // the transfer module (394-396) instead of a viewer.
        new("decline-item-giver-absent") { GiverPresent = false },
        // The copy owned by someone else: the move's principal is the copy's
        // own owner, not the acceptor's.
        new("decline-item-owned-by-other") { CopyOwnedByOther = true },
        new("task-accept-folder-owned-by-other")
        {
            Dialog = (byte)InstantMessageDialog.TaskInventoryAccepted,
            CopyIsFolder = true,
            CopyOwnedByOther = true,
        },
    ];

    /// <summary>
    /// Q854 (P5.101): one move the viewer's own packet raised, recorded at
    /// <c>Scene.MoveInventoryItem</c> — the method
    /// <c>Scene.SubscribeToClientInventoryEvents</c> (3670-3690) binds
    /// <c>OnMoveInventoryItem</c> to — over a fake inventory service and a fake
    /// viewer.
    ///
    /// The recording starts where the pin's packet handler ends.
    /// <c>LLClientView.HandleMoveInventoryItem</c>
    /// (<c>Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs</c>
    /// 10525-10545) has already built one <c>InventoryItemBase</c> per
    /// <c>InventoryData</c> block with <c>c.m_agentId</c> as its owner, the
    /// block's <c>FolderID</c> and <c>Util.FieldToString(datablock.NewName)</c>,
    /// and raised the event once for the whole list; the decode from the wire to
    /// that list is Ferroan's circuit's and is proved by
    /// <c>an_inventory_move_packet_posts_the_scene_call</c>, not here. What
    /// follows is the scene's half, which is the half Ferroan's region ports:
    /// the one <c>MoveItems</c> call, the read-backs in packet order, and one
    /// <c>SendBulkUpdateInventory</c> per row that came back.
    /// </summary>
    record MoveCase(
        string Name,
        /// The blocks the packet carried, in packet order.
        MoveBlock[] Items,
        /// The item ids the service has nothing for, so the read-back answers
        /// null and the pin sends nothing for that block (1697).
        string[] Missing,
        /// <c>MoveItems</c> answers false, so 1692 warns and the read-backs run
        /// whatever it said.
        bool MoveRefused = false);

    /// <summary>One <c>InventoryData</c> block: what the handler reads off it.</summary>
    record MoveBlock(string Id, string Folder, string Name);

    // Q854's ids. Every one is declared above `Moves` because a static field's
    // initialiser runs before the next one's in textual order: an id declared
    // below the array would read as `UUID.Zero` inside it and the recording
    // would carry zeros without failing.
    static readonly UUID MoveAsset = new("00000000-0000-4000-8000-000000000090");
    static readonly UUID MoveFolderA = new("00000000-0000-4000-8000-000000000091");
    static readonly UUID MoveFolderB = new("00000000-0000-4000-8000-000000000092");
    static readonly UUID MoveItemA = new("00000000-0000-4000-8000-000000000093");
    static readonly UUID MoveItemB = new("00000000-0000-4000-8000-000000000094");

    static readonly MoveCase[] Moves =
    [
        // The mover's two items in one packet: one call for the whole list, two
        // read-backs in packet order, two elements.
        new(
            "move-two-items",
            [
                new(MoveItemA.ToString(), MoveFolderA.ToString(), "First"),
                new(MoveItemB.ToString(), MoveFolderB.ToString(), "Second"),
            ],
            []),
        // A block the service has nothing for: 1697's null test skips that
        // element, so the recording carries one and not two.
        new(
            "move-missing-row",
            [
                new(MoveItemA.ToString(), MoveFolderA.ToString(), "First"),
                new(MoveItemB.ToString(), MoveFolderB.ToString(), "Second"),
            ],
            [MoveItemB.ToString()]),
        // The service refusing the move: 1692 warns and the read-backs run
        // whatever it said, so this row records exactly what `move-two-items`
        // records — the refusal is a log line and nothing else, and a
        // implementation that skips the read-backs on a refusal differs here.
        new(
            "move-refused",
            [
                new(MoveItemA.ToString(), MoveFolderA.ToString(), "First"),
                new(MoveItemB.ToString(), MoveFolderB.ToString(), "Second"),
            ],
            [],
            MoveRefused: true),
        // No blocks at all. The handler builds `items` outside its `foreach`
        // (10532-10543) and raises the event whatever the packet carried, so
        // the scene still makes the one call — with no ids in it — and loops
        // zero times. Ferroan skips that call; the divergence is recorded here
        // and in docs/found/Q854.md, and the replay asserts it.
        new("move-no-blocks", [], []),
    ];

    /// <summary>
    /// Q855 (P5.102): one removal the viewer's own packets raised, recorded at
    /// <c>Scene.RemoveInventoryItem</c> (1855-1863) and
    /// <c>Scene.RemoveInventoryFolder</c> (1871-1875) — the two methods
    /// <c>Scene.SubscribeToClientInventoryEvents</c> (3670-3690) binds
    /// <c>OnRemoveInventoryItem</c> and <c>OnRemoveInventoryFolder</c> to — over
    /// a fake inventory service.
    ///
    /// The recording starts where the pin's packet handlers end.
    /// <c>LLClientView.HandleRemoveInventoryItem</c>
    /// (<c>Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs</c>
    /// 10547-10559), <c>HandleRemoveInventoryFolder</c> (10561-10573) and
    /// <c>HandleRemoveInventoryObjects</c> (10575-10590) have already built one
    /// <c>List&lt;UUID&gt;</c> per packet block and raised the events; the decode
    /// from the wire to those lists is Ferroan's circuit's and is proved by
    /// <c>the_three_removal_packets_post_the_circuits_agent_and_the_packet_ids</c>,
    /// not here. What follows is the scene's half, which is the half Ferroan's
    /// region ports: one <c>DeleteItems</c> or <c>DeleteFolders</c> call for the
    /// whole list, with <c>remoteClient.AgentId</c> as its principal, and nothing
    /// sent to the viewer.
    /// </summary>
    record RemoveCase(
        string Name,
        /// The <c>FolderData.FolderID</c> ids the packet carried, in packet
        /// order, and nil among them.
        string[] Folders,
        /// The <c>ItemData.ItemID</c> ids the packet carried, in packet order.
        string[] Items,
        /// Whether the packet raises the folder event. 270 does not, 276 and 284
        /// do.
        bool RaiseFolder = true,
        /// Whether the packet raises the item event. 276 does not, 270 and 284
        /// do; 284 raises the folder one first and clears its one list between
        /// the two (10586).
        bool RaiseItem = true);

    // Q855's ids, declared above `Removals` for the reason `MoveAsset` above
    // records: a static field's initialiser runs before the next one's in textual
    // order, so an id declared below the array would read as `UUID.Zero` inside
    // it and a case meant to carry a nil folder id would be indistinguishable
    // from one that lost its id.
    //
    // `B0`-`B3` and not the next free run after Q854's `90`-`94`: `UUID.Parse`
    // is case-insensitive, so `A0`-`A3` would have been the same ids as the rig's
    // own `a0`-`a2` (the object folder, the trash folder and the destination),
    // and a removal case would have been indistinguishable from a give case that
    // happened to name the same id.
    static readonly UUID RemoveFolderA = new("00000000-0000-4000-8000-0000000000B0");
    static readonly UUID RemoveFolderB = new("00000000-0000-4000-8000-0000000000B1");
    static readonly UUID RemoveItemA = new("00000000-0000-4000-8000-0000000000B2");
    static readonly UUID RemoveItemB = new("00000000-0000-4000-8000-0000000000B3");

    static readonly RemoveCase[] Removals =
    [
        // 284, `RemoveInventoryObjects`: both lists in one packet. One call per
        // list and not one per id, folders first — the order 10584 and 10589
        // raise the two events in.
        new(
            "remove-two-folders-and-two-items",
            [RemoveFolderA.ToString(), RemoveFolderB.ToString()],
            [RemoveItemA.ToString(), RemoveItemB.ToString()]),
        // 270, `RemoveInventoryItem`: the items leg alone.
        new(
            "remove-items-only",
            [],
            [RemoveItemA.ToString(), RemoveItemB.ToString()],
            RaiseFolder: false),
        // 276, `RemoveInventoryFolder`: the folders leg alone.
        new(
            "remove-folders-only",
            [RemoveFolderA.ToString(), RemoveFolderB.ToString()],
            [],
            RaiseItem: false),
        // A nil folder id, which the packet carries and the pin does not check.
        // It reaches `DeleteFolders` and the fake records it, because at the pin
        // the service's trash walk is what passes it over
        // (`XInventoryService.cs` 608-609) and silently. Ferroan filters it out
        // before the call and reports it under `inventory.remove-nil-folder`, so
        // this row is the divergence and the replay asserts it.
        new(
            "remove-a-nil-folder-id",
            [RemoveFolderA.ToString(), UUID.Zero.ToString(), RemoveFolderB.ToString()],
            [],
            RaiseItem: false),
        // No ids at all: 270 with no `InventoryData`, 276 with no `FolderData`
        // and 284 with neither list. The handlers build their list outside the
        // `foreach` and raise the event whatever the packet carried, so the pin
        // and Ferroan both spend the request each raised event costs, with no
        // list term in either. What is left is the argument and the answer the
        // rig's fake supplies (1257-1282); docs/found/Q855.md records the rest.
        new("remove-no-ids", [], []),
    ];

    /// <summary>
    /// Q912 (P5.118): the three edits a viewer makes to an item it already has —
    /// `UpdateInventoryItem` (266), `CopyInventoryItem` (269) and
    /// `LinkInventoryItem` (426) — recorded at the scene's own methods, which is
    /// where the pin's packet handlers end.
    ///
    /// The recording starts where those handlers end.
    /// `LLClientView.HandleUpdateInventoryItem`
    /// (`Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs`
    /// 10479-10509), `HandleCopyInventoryItem` (10511-10523) and
    /// `HandleLinkInventoryItem` (10429-10442) have already read the packet's
    /// blocks and raised the events; the decode from the wire to those arguments
    /// is Ferroan's circuit's and is proved by its own tests, not here. What
    /// follows is the scene's half, which is the half Ferroan's region ports:
    /// `Scene.UpdateInventoryItem` (`Scene.Inventory.cs` 1016-1166),
    /// `Scene.CopyInventoryItem` (1592-1645) and the private
    /// `Scene.HandleLinkInventoryItem` (1804-1848), each over a fake inventory
    /// service and a fake viewer.
    ///
    /// `ChangeInventoryItemFlags` (271) is not among the three. The pin subscribes
    /// no handler for its event — <see cref="InventorySubscriptions"/> records the
    /// eighteen that are subscribed — so the packet is dead there and Ferroan
    /// answers it with no arm.
    /// </summary>
    record UpdateCase(
        string Name,
        /// The packet's `InventoryData` blocks, in packet order. The handler loops
        /// them (10485) and raises the event once per block, so the scene method
        /// runs once per block.
        UpdateBlock[] Items,
        /// What the fake inventory service holds, by id. A row absent from this
        /// list is one `GetItem` answers null for.
        EditRow[] Stored,
        /// The write on the first block that reaches it throws. The pin's connector
        /// catches nothing (`XInventoryServicesConnector.cs` 448-485), so the throw
        /// escapes 1141 and out of the handler's loop at 10485, which carries no
        /// `try`: the blocks behind it are neither written nor answered.
        bool WriteThrows = false);

    /// <summary>
    /// One `UpdateInventoryItemPacket.InventoryData` block, as
    /// `LLClientView.HandleUpdateInventoryItem` (10479-10509) reads it. The
    /// fourteen assignments at 10489-10502 are the whole of it; `CallbackID`,
    /// `CreatorID`, `OwnerID`, `BaseMask` and `CRC` are on the wire and the
    /// handler reads none of them, so no case carries them.
    /// </summary>
    record UpdateBlock(
        string ItemId,
        string Name,
        string Description = "",
        string TransactionId = NoUuid,
        string FolderId = NoUuid,
        string GroupId = NoUuid,
        bool GroupOwned = false,
        uint GroupMask = 0,
        uint NextOwnerMask = 0,
        uint EveryoneMask = 0,
        /// Zero is the viewer's "newly created" and 1120-1121 stamps the run's own
        /// time for it; a non-zero one is assigned over the stored item's at 1123,
        /// the line 1117 also assigns and is then overwritten by.
        int CreationDate = EditFixedDate,
        /// Assigned over the stored item's at 1127, whatever it was.
        sbyte InvType = (sbyte)InventoryType.Object,
        int SalePrice = 0,
        byte SaleType = 0,
        /// The low byte is merged into the stored item's flags at 1035 for every
        /// block; the rest is read only inside the `NextPermissions != 0` block.
        uint Flags = 0);

    /// <summary>
    /// One `CopyInventoryItemPacket.InventoryData` block, as
    /// `LLClientView.HandleCopyInventoryItem` (10511-10523) raises it: the five
    /// arguments the event carries and nothing else, one invocation per block.
    /// </summary>
    record CopyBlock(
        uint CallbackId,
        /// `OldAgentID`. Compared with the circuit's agent at 1620 and with the
        /// library root's owner at 1621-1623, and never trusted: the read at 1605
        /// uses the circuit's own agent.
        string OldAgentId,
        string OldItemId,
        string NewFolderId,
        /// `NewName` through `Util.FieldToString`. Empty means the source's name:
        /// 1617-1618 replaces it before anything is built.
        string NewName);

    record CopyCase(
        string Name,
        /// The packet's blocks, in packet order.
        CopyBlock[] Items,
        EditRow[] Stored,
        /// The fake's `AddItem` answers false on every call, so
        /// `Scene.AddInventoryItem` (614-672) walks its fallback and comes back
        /// false too and 1779-1785 raises the dialog module's alert.
        bool RefuseAdd = false,
        /// Q941: the fake's `AddItem` answers false on this case's FIRST call and
        /// `true` on the second, which is what `LinkCase.RefuseFirstAdd` asks of
        /// the link road and what 652-664 needs: the packet's own folder is
        /// refused, the fallback folder takes the item, 658's
        /// `originalFolder.IsNotZero()` holds and `ChangePlacement` (674-688) tells
        /// the viewer the item did not go where the packet said, ahead of 1777's
        /// reply. `RefuseAdd` above refuses every call and so reaches 1779-1785's
        /// alert instead; `ObserveCopy` refuses a case asking for both, for the
        /// reason `ObserveLink` refuses `AllowCreate` together with
        /// `ScriptCreatorsAreAdminsOnly`: the recording could not say which refusal
        /// ran.
        bool RefuseFirstAdd = false,
        /// When set, a library service is registered whose root folder is owned by
        /// this agent and holds `Library` as its one row. That is what 1599-1601
        /// reads before the agent's own inventory and 1621-1623 reads to choose
        /// the arm. Null registers none, and `Scene.LibraryService` then answers
        /// null (`Scene.cs` 693-699 over `SceneBase.cs` 493-499) and both legs are
        /// skipped, as they are in a region with no library module.
        string LibraryOwner = null,
        EditRow Library = null);

    record LinkCase(
        string Name,
        uint CallbackId,
        string FolderId,
        /// `InventoryBlock.OldItemID`. The linked item's id, which travels as the
        /// new item's **asset** id (1839); the pin's own `<remarks>` at 1791-1793
        /// records that this is what the viewer expects.
        string OldItemId,
        /// `InventoryBlock.Type`, the new item's asset type (1839).
        sbyte Type,
        /// `InventoryBlock.InvType`, the new item's inventory type (1839) and the
        /// argument 1812's gate tests.
        sbyte InvType,
        /// `InventoryBlock.Name` through `Util.FieldToString` (10436), which is the
        /// new item's name and not this case's own name — the two cannot share the
        /// field.
        string ItemName,
        string Description = "",
        /// Carried to the scene method (10434) and read by nothing: the private
        /// core at 1745-1786 takes no transaction argument.
        string TransactionId = NoUuid,
        /// Whether a scene presence is installed for the linker, which is what
        /// 1815's `TryGetScenePresence` answers.
        bool Present = true,
        /// What the permissions hub's create handler answers, which is what 1812's
        /// `CanCreateUserInventory` reads. With no handler subscribed the hub
        /// answers true (`Scene.Permissions.cs` 1185-1197), which is what a region
        /// with no `DefaultPermissionsModule` sees; a region with one has
        /// `PermissionsModule` subscribed at 315, whose handler is
        /// `PermissionsModule.cs` 2478-2488.
        ///
        /// The rig can answer that gate two ways, and a case may ask for only one.
        /// `false` subscribes a handler written here that answers `false` and
        /// nothing else, so the case witnesses the hub's walk and the gate's effect
        /// over 1812 and no part of the module's own rule; that is what
        /// `link-refused-by-the-create-gate` records.
        /// `LinkCase.ScriptCreatorsAreAdminsOnly` registers the pin's own
        /// `DefaultPermissionsModule` and lets 2478-2488 answer, so the refusal is
        /// the shipped policy's and not this file's. Asking for both would put two
        /// handlers on the hub and leave the recording unable to say which one
        /// refused, so `ObserveLink` refuses the combination.
        bool AllowCreate = true,
        /// Q912: the fake `AddItem` answers `false` on this case's FIRST call and
        /// `true` on the second. That is the shape 652-664 needs: the packet's own
        /// folder is refused, the fallback folder takes the item, 658's
        /// `originalFolder.IsNotZero()` holds and `ChangePlacement` (674-688) tells
        /// the viewer the item did not go where the packet said. Every other link
        /// case answers `true` on the first call. `CopyCase.RefuseAdd`, which
        /// refuses every call and so reaches 1779-1785's alert instead, is a
        /// different flag on a different case and is left alone.
        bool RefuseFirstAdd = false,
        /// Q912: register the pin's own `DefaultPermissionsModule` over a config
        /// that restricts script creation to administrators, so 1812's gate is
        /// answered by `PermissionsModule.cs` 2478-2488 rather than by a handler
        /// this file wrote. See `link-lsl-creation-restricted-to-administrators`
        /// for the two settings and what the case records.
        bool ScriptCreatorsAreAdminsOnly = false);

    /// <summary>
    /// A row's default asset type, named because a record's parameter shadows the
    /// type of the same name inside its own default expression, so
    /// `int AssetType = (int)AssetType.Object` cannot resolve `AssetType`. The
    /// inventory type's default does not have that problem: no parameter of the
    /// record is named `InventoryType`.
    /// </summary>
    const int EditObjectAssetType = (int)AssetType.Object;

    /// <summary>
    /// One item the fake inventory service holds: an update's stored row
    /// (`Scene.Inventory.cs` 1027's `GetItem`), a copy's source (1605's) or a
    /// library's row (1601's). Every field is one the scene reads, so each is a
    /// case's own choice. `Owner` is the agent whose inventory holds the row and
    /// the one 1030-1031 compares with the viewer's; `CreatorId` is the text
    /// 1071's third clause reads through `CreatorIdAsUuid` and 1626 copies onto
    /// the new item.
    /// </summary>
    record EditRow(
        string ItemId,
        string Owner,
        string CreatorId,
        string Name,
        string Description = "",
        string AssetId = NoUuid,
        string ExperienceId = NoUuid,
        string CreatorData = "",
        string GroupId = NoUuid,
        uint CurrentPermissions = FullPerm,
        uint BasePermissions = FullPerm,
        uint NextPermissions = 0,
        uint EveryOnePermissions = 0,
        uint GroupPermissions = 0,
        uint Flags = 0,
        int AssetType = EditObjectAssetType,
        int InvType = (int)InventoryType.Object,
        int CreationDate = FixedDate,
        int SalePrice = 0,
        byte SaleType = 0);

    // Q912's ids, declared above the three case arrays for the reason `MoveAsset`
    // and `RemoveFolderA` above record: a static field's initialiser runs before
    // the next one's in textual order, so an id declared below an array would read
    // as `UUID.Zero` inside it. `C0`-`CC` and not the next free run after Q855's
    // `B0`-`B3`: `UUID.Parse` is case-insensitive, so a lowercase run would have
    // been the same ids as the rig's own, and `90`-`94`, `B0`-`B3` and `900` are
    // Q854's, Q855's and the folder walk's.
    static readonly UUID EditFolderA = new("00000000-0000-4000-8000-0000000000C0");
    static readonly UUID EditFolderB = new("00000000-0000-4000-8000-0000000000C1");
    static readonly UUID EditItemA = new("00000000-0000-4000-8000-0000000000C2");
    static readonly UUID EditItemB = new("00000000-0000-4000-8000-0000000000C3");
    static readonly UUID EditItemC = new("00000000-0000-4000-8000-0000000000C4");
    static readonly UUID EditItemD = new("00000000-0000-4000-8000-0000000000C5");
    static readonly UUID EditAsset = new("00000000-0000-4000-8000-0000000000C6");
    static readonly UUID EditLibraryRoot = new("00000000-0000-4000-8000-0000000000C7");
    static readonly UUID EditLibraryItem = new("00000000-0000-4000-8000-0000000000C8");
    static readonly UUID EditGroup = new("00000000-0000-4000-8000-0000000000C9");
    static readonly UUID EditParentFolder = new("00000000-0000-4000-8000-0000000000CA");

    /// <summary>
    /// The name the rig's <c>GetFolder</c> fake gives the folder
    /// <c>Scene.ChangePlacement</c>'s 680 read answers, which is the text 685
    /// appends to the placement alert after <c>" under "</c>.
    ///
    /// The read is <c>GetFolder(f.Owner, f.ParentID)</c> over the *fallback*
    /// folder, and the fallback a link reaches is the root
    /// <see cref="EditRootFolder"/> builds, whose own <c>ParentID</c> is
    /// <c>UUID.Zero</c> — so a real inventory tree has no folder to answer and the
    /// pin's 684-685 would take its <c>null</c> branch and leave the alert at
    /// <c>"The item was placed in folder root"</c>. The fake answers a folder
    /// instead, which is what witnesses the <c>" under "</c> clause at all, and the
    /// name says what the fake is standing in for rather than reading like a folder
    /// a shipped service returned.
    /// </summary>
    const string EditParentFolderName = "the root's parent";

    // Q948's ids, as constants and not as the `static readonly UUID`s the runs above
    // use, because a record's default argument has to be a compile-time constant and
    // a `UUID` is not one (`NoUuid` above is the same reason). `D0`-`D6` and not
    // `CB`-`CD`: the run above reserves `C0`-`CC` and the next free run after it
    // starts at `D0`.
    const string CreateFolderId = "00000000-0000-4000-8000-0000000000D0";
    const string CreateParentId = "00000000-0000-4000-8000-0000000000D1";
    const string CreateStoredId = "00000000-0000-4000-8000-0000000000D2";
    const string CreateStoredParentId = "00000000-0000-4000-8000-0000000000D3";
    const string CreateReplacedAssetId = "00000000-0000-4000-8000-0000000000D4";
    const string CreateEnvironmentAssetId = "00000000-0000-4000-8000-0000000000D5";
    const string CreateTransactionId = "00000000-0000-4000-8000-0000000000D6";

    // Q948 review FIX 1's ids, in the next free run after the create block's
    // `D0`-`D6`, and constants for the reason recorded at `CreateFolderId`.
    // `CategoryCap` is the name the bunch registers at 293 and the one the replay
    // reads out of the registry at `Caps.CapsHandlers`.
    const string CategoryCap = "CreateInventoryCategory";
    const string CategoryAgent = "00000000-0000-4000-8000-0000000000E0";
    const string CategoryFolderId = "00000000-0000-4000-8000-0000000000E1";
    const string CategoryParentId = "00000000-0000-4000-8000-0000000000E2";

    // The parent 1257's double check reads back, and not `CategoryParentId` over:
    // 1261-1267 build the reply over the row the service answered, so two shared
    // constants would leave a reply over the row 1252 constructed byte-identical and
    // the `parent_id` term witnessing nothing. `E3` is the next free id in the run and
    // the same length as `E2`, so the recorded body's length does not move.
    const string CategoryReadParentId = "00000000-0000-4000-8000-0000000000E3";

    /// <summary>
    /// Q948 review FIX 1: the two documents 1225-1250 refuses for a reason its own
    /// four terms cannot spell — a map with no <c>type</c> key at all, and one whose
    /// <c>type</c> is a string and not an integer. Every other body in the block is
    /// either <see cref="CategoryBody"/> or a document with a shape of its own, and
    /// these two are the shapes left.
    /// </summary>
    const string CategoryBodyNoType =
        "<llsd><map><key>folder_id</key><uuid>" + CategoryFolderId + "</uuid><key>parent_id</key>"
        + "<uuid>" + CategoryParentId + "</uuid><key>name</key><string>A New Category</string></map></llsd>";

    const string CategoryBodyStringType =
        "<llsd><map><key>folder_id</key><uuid>" + CategoryFolderId + "</uuid><key>parent_id</key>"
        + "<uuid>" + CategoryParentId + "</uuid><key>name</key><string>A New Category</string>"
        + "<key>type</key><string>6</string></map></llsd>";

    /// <summary>
    /// The creation date a create case carries when it is not testing the decoder's
    /// own clock. <c>LLClientView.HandleCreateInventoryItem</c> (10411-10427) raises
    /// the event with <c>Util.UnixTimeSinceEpoch()</c> at 10426 and the module hands
    /// that value straight to <c>Scene.CreateNewInventoryItem</c>, which stores it in
    /// the item at 1770, so a case that names its own date witnesses the pass-through
    /// and a case that leaves this null witnesses the clock.
    /// </summary>
    const int CreateFixedDate = 1_600_000_000;

    /// <summary>
    /// The session the rig's <c>WriterHarness</c> names for the two cases that
    /// walk 661's fallback — the link's and the copy's <c>RefuseFirstAdd</c>
    /// case — and which 13574's <c>SessionID</c> therefore carries into the
    /// removal element. The rig's viewer has no circuit to take
    /// one from, so the harness is told it; the recording carries the value
    /// literally, and the two Rust replays seat their viewer over the same
    /// constant, which is what makes the recorded bytes comparable field for
    /// field against what Ferroan's writers build.
    /// </summary>
    static readonly UUID WriterSession = new("00000000-0000-4000-8000-000000000091");

    /// <summary>The id a packet's nil fields carry, written out because a record's
    /// default has to be a compile-time constant and a `UUID` is not one.</summary>
    const string NoUuid = "00000000-0000-0000-0000-000000000000";

    /// <summary>
    /// The creation date an update block carries when a case is not testing 1120's
    /// zero. A block's date is assigned over the stored item's at 1117, so the
    /// default has to be a value the recording can name and that is not the run's
    /// own clock.
    /// </summary>
    const int EditFixedDate = 1_600_000_000;

    /// <summary>
    /// The masks 1638-1642 hand a copy of another agent's transferable item: the
    /// source's next-owner mask four times, the source's everyone mask narrowed by
    /// it, and its group mask. `All` carries no export bit
    /// (`PermissionMask`: `All` is 0x8e000, `AllAndExport` 0x9e000), so the
    /// everyone narrowing keeps `Copy` and drops `Export`.
    /// </summary>
    const uint EditTransferableNext = (uint)(Mask.Move | Mask.Copy | Mask.Modify | Mask.Transfer);

    /// <summary>
    /// Q912: the owner and the creator a library row carries, which is Ferroan's
    /// library uuid and not any agent's.
    ///
    /// Ferroan's library reader stamps every row it reads with the library's own
    /// uuid — `crates/ferroan-services/src/library.rs` 72's `OWNER_TEXT` at 407
    /// and 409 — and the Nini tree it reads carries no creator key, so a library
    /// row created by anybody else is not representable there. The pin's fake
    /// lets a case choose the root's owner and the row's creator freely; choosing
    /// this uuid for both is what makes the two library rows replayable, and it
    /// is the value a shipped `DefaultLibrary` archive has. `docs/found/Q912.md`
    /// records the narrowing: the pin copies whatever its row's `CreatorId` says
    /// and Ferroan copies the library's own.
    /// </summary>
    const string EditLibraryOwner = "11111111-1111-0000-0000-000100bba000";

    static readonly UpdateCase[] Updates =
    [
        // A rename whose block carries no next-owner mask. 1062's own comment is
        // the pin's — "Use this to determine validity. Can never be 0 if valid" —
        // so 1035 merges the block's low byte into the flags, 1054-1055 copy the
        // name, and nothing else happens: no write and no reply. The stored row
        // carries the new name because the pin mutates the object it read and
        // never tells the service, which is what a fake handing back the same
        // instance records.
        new(
            "update-rename-without-next-mask",
            [new(EditItemA.ToString(), "Renamed")],
            [new(EditItemA.ToString(), Sender.ToString(), Sender.ToString(), "Old Name")]),
        // The same rename with a next-owner mask, which opens 1062-1142: the write
        // happens and `sendUpdate` stays false, so 1156 sends nothing. 1103's
        // comparison differs from the row's zero next mask, so the item takes
        // `ObjectOverwriteNextOwner` (1048576).
        new(
            "update-rename-with-next-mask",
            [new(EditItemA.ToString(), "Renamed", NextOwnerMask: (uint)(Mask.Move | Mask.Transfer))],
            [new(EditItemA.ToString(), Sender.ToString(), Sender.ToString(), "Old Name")]),
        // 1038-1042: a landmark whose name lost the `"HG "` prefix gets it back,
        // and that is what makes 1157 fire for an edit that touched no permission.
        // The block's description carries an `'@'`, so 1047 is false and the tail
        // below is not restored twice over.
        new(
            "update-landmark-hg-prefix",
            [new(EditItemB.ToString(), "Renamed", Description: "Elsewhere @ http://example.test/y")],
            [new(
                EditItemB.ToString(), Sender.ToString(), Sender.ToString(), "HG A Place",
                Description: "A place @ http://example.test/x",
                AssetType: (int)AssetType.Landmark)]),
        // 1044-1052: the `"@ htt…"` tail of a landmark description is restored when
        // the new one carries no `'@'` at all, which is the viewer's way of saying
        // it did not mean to drop it. The name keeps its prefix, so only this rule
        // fires. The block carries a next-owner mask, so the write happens too and
        // the reply and the write are witnessed in one row.
        new(
            "update-landmark-url-tail",
            [new(EditItemB.ToString(), "HG A Place", Description: "A place", NextOwnerMask: (uint)Mask.Move)],
            [new(
                EditItemB.ToString(), Sender.ToString(), Sender.ToString(), "HG A Place",
                Description: "A place @ http://example.test/x",
                AssetType: (int)AssetType.Landmark)]),
        // The same landmark with a new description that does carry an `'@'`: 1047's
        // test is false, the tail is not restored and `sendUpdate` stays false, so
        // there is a write and no reply. This is the row that tells the tail rule
        // apart from one that restores whenever a tail is there.
        new(
            "update-landmark-keeps-a-new-at",
            [new(EditItemB.ToString(), "HG A Place", Description: "Elsewhere @ http://example.test/y", NextOwnerMask: (uint)Mask.Move)],
            [new(
                EditItemB.ToString(), Sender.ToString(), Sender.ToString(), "HG A Place",
                Description: "A place @ http://example.test/x",
                AssetType: (int)AssetType.Landmark)]),
        // 1028 false: the service has nothing for the id, so 1160-1165 logs one
        // line and the block is skipped. Nothing is written and nothing is sent.
        new(
            "update-missing-row",
            [new(EditItemA.ToString(), "Renamed", NextOwnerMask: (uint)Mask.Move)],
            []),
        // 1030-1031: an item the viewer does not own is refused by a bare `return`,
        // and the pin raises the scene method **once per block** inside the
        // handler's loop (10485-10508, which carries no `try`), so the refusal is
        // this block's and not the packet's. Two blocks, the first owned by another
        // agent: the second is still written. Nothing is logged on the refusal, as
        // the pin logs nothing there.
        new(
            "update-one-block-of-another-agent-s-one-block-of-its-own",
            [
                new(EditItemA.ToString(), "Not Mine", NextOwnerMask: (uint)Mask.Move),
                new(EditItemB.ToString(), "Mine", NextOwnerMask: (uint)Mask.Move),
            ],
            [
                new(EditItemA.ToString(), Other.ToString(), Other.ToString(), "Theirs"),
                new(EditItemB.ToString(), Sender.ToString(), Sender.ToString(), "Mine"),
            ]),
        // 1135-1139's wearable rule is unreachable at the pin, and this row is the
        // witness. 1035 has already put the block's low byte — and so its low
        // nibble — on the stored item, so by 1135 `(item.Flags & 0xf) == 0` and
        // `(itemUpd.Flags & 0xf) != 0` cannot both hold: the folded nibble the block
        // fills is merged in whole and `sendUpdate` stays false. An implementation
        // that fires the reply here differs from the recording.
        new(
            "update-wearable-folded-nibble",
            [new(
                EditItemC.ToString(), "Worn", NextOwnerMask: (uint)Mask.Move,
                Flags: (uint)(Mask.FoldedTransfer | Mask.FoldedModify | Mask.FoldedCopy | Mask.FoldedExport),
                InvType: (sbyte)InventoryType.Wearable)],
            [new(
                EditItemC.ToString(), Sender.ToString(), Sender.ToString(), "Worn",
                InvType: (int)InventoryType.Wearable)]),
        // 1144-1147: a non-zero transaction id takes the pin's other branch, so the
        // item is stored and nothing is sent — even here, where the landmark rules
        // made `sendUpdate` true. The next-owner mask is set because 1062 gates the
        // write at 1141 and a block without one is stored by neither branch;
        // `update-rename-without-next-mask` is that case, and the pair is what tells
        // the two doors apart. `AgentTransactionsModule` is null in the rig and the
        // pin's `?.` at 1146 makes that a no-op. Ferroan has no
        // asset-transaction machinery at all and takes the same observable;
        // docs/found/Q912.md records it.
        new(
            "update-under-a-transaction-id",
            [new(
                EditItemB.ToString(), "Renamed", NextOwnerMask: (uint)Mask.Move,
                TransactionId: EditGroup.ToString())],
            [new(
                EditItemB.ToString(), Sender.ToString(), Sender.ToString(), "HG A Place",
                AssetType: (int)AssetType.Landmark)]),
        // 1071's third clause: the viewer is not the item's creator, so export may
        // not be changed. 1083 finds export already on the stored item's everyone
        // mask, so 1085-1086 force the next-owner mask to `All` (581632 — which
        // carries no export bit of its own) and put export back on everyone's.
        new(
            "update-export-denied-keeps-export",
            [new(
                EditItemD.ToString(), "Exported", NextOwnerMask: (uint)Mask.Move,
                EveryoneMask: (uint)Mask.Export)],
            [new(
                EditItemD.ToString(), Sender.ToString(), Creator.ToString(), "Exported",
                EveryOnePermissions: (uint)Mask.Export)]),
        // The deny arm's other branch: export was not on the stored item, so 1090
        // takes it off what the viewer asked for and 1109 leaves everyone's mask
        // where it was. The block asked for export and the item has none.
        new(
            "update-export-denied-clears-export",
            [new(
                EditItemD.ToString(), "Exported", NextOwnerMask: (uint)Mask.Move,
                EveryoneMask: (uint)Mask.Export)],
            [new(EditItemD.ToString(), Sender.ToString(), Creator.ToString(), "Exported")]),
        // 1071's three clauses all false — the base mask carries `All | Export`,
        // the current mask carries export and the viewer is the creator — so the
        // allow arm runs and 1096-1099 force full permissions when the new state is
        // exportable. 1103 and 1107 then differ from what the row held and set
        // `ObjectOverwriteNextOwner` (1048576) and `ObjectOverwriteEveryone`
        // (524288).
        new(
            "update-export-allowed-forces-all",
            [new(
                EditItemD.ToString(), "Exported", NextOwnerMask: (uint)Mask.Move,
                EveryoneMask: (uint)Mask.Export)],
            [new(
                EditItemD.ToString(), Sender.ToString(), Sender.ToString(), "Exported",
                NextPermissions: (uint)(Mask.Move | Mask.Transfer),
                BasePermissions: FullPerm,
                CurrentPermissions: FullPerm)]),
        // The group, the sale and the creation date, all inside 1062's block. 1111's
        // comparison differs so the item takes `ObjectOverwriteGroup` (262144);
        // 1115-1116 take the block's group; 1120-1121 stamp a zero creation date
        // with the run's own time, which the recording carries as a fact and not a
        // value; 1129's comparison differs so the item takes `ObjectSlamSale`
        // (4096); and 1135's wearable test is false because the type is not one.
        new(
            "update-group-sale-and-a-zero-creation-date",
            [new(
                EditItemC.ToString(), "Sold", GroupId: EditGroup.ToString(), GroupOwned: true,
                GroupMask: (uint)Mask.Copy, CreationDate: 0, SalePrice: 500, SaleType: 1,
                NextOwnerMask: (uint)Mask.Move)],
            [new(EditItemC.ToString(), Sender.ToString(), Sender.ToString(), "Sold")]),
        // A write that throws on the first block. The connector catches nothing, so
        // the throw escapes 1141 and out of the handler's loop at 10485: the second
        // block is never read, never written and never answered. This is the second
        // of the two failures 266 has, and the other — a row the service has
        // nothing for — skips one block and carries on, as `update-missing-row`
        // records.
        new(
            "update-a-write-that-throws",
            [
                new(EditItemA.ToString(), "First", NextOwnerMask: (uint)Mask.Move),
                new(EditItemB.ToString(), "Second", NextOwnerMask: (uint)Mask.Move),
            ],
            [
                new(EditItemA.ToString(), Sender.ToString(), Sender.ToString(), "First"),
                new(EditItemB.ToString(), Sender.ToString(), Sender.ToString(), "Second"),
            ],
            WriteThrows: true),
    ];

    static readonly CopyCase[] Copies =
    [
        // The copier's own item, so 1620-1629's arm: every mask the source has,
        // carried over whole. The source's creator text, creator data and
        // experience id travel with it (1626, 1629), and the reply carries the
        // block's own callback id.
        new(
            "copy-own-item",
            [new(77, Sender.ToString(), EditItemA.ToString(), EditFolderA.ToString(), "A Copy")],
            [new(
                EditItemA.ToString(), Sender.ToString(), Sender.ToString(), "Source",
                Description: "a description", AssetId: EditAsset.ToString(),
                ExperienceId: EditGroup.ToString(), CreatorData: "a profile url;Fixture Creator")]),
        // 1617-1618: an empty new name is the source's.
        new(
            "copy-own-item-with-an-empty-name",
            [new(78, Sender.ToString(), EditItemA.ToString(), EditFolderA.ToString(), "")],
            [new(EditItemA.ToString(), Sender.ToString(), Sender.ToString(), "Source", AssetId: EditAsset.ToString())]),
        // 1613-1614: an item without the copy bit is refused, and the refusal is a
        // bare `return` — no add, no reply, and the next block would still run.
        new(
            "copy-an-item-without-the-copy-bit",
            [new(79, Sender.ToString(), EditItemA.ToString(), EditFolderA.ToString(), "A Copy")],
            [new(
                EditItemA.ToString(), Sender.ToString(), Sender.ToString(), "Source",
                CurrentPermissions: FullPerm & ~(uint)Mask.Copy, AssetId: EditAsset.ToString())]),
        // 1631-1642's other arm, reached because the packet named another agent. The
        // read at 1605 still used the circuit's own agent, so the viewer is told
        // nothing about an item it does not own and gets the stricter of the two
        // mask sets: the source's next-owner mask four times, its everyone mask
        // narrowed by it and its group mask. 1635-1636's second clause reads no gate
        // that can move it in any of the three region states, so the arm reduces to
        // the transfer bit and docs/found/Q912.md records why.
        new(
            "copy-another-agent-s-transferable-item",
            [new(80, Other.ToString(), EditItemB.ToString(), EditFolderA.ToString(), "A Copy")],
            [new(
                EditItemB.ToString(), Other.ToString(), Other.ToString(), "Theirs",
                AssetId: EditAsset.ToString(), NextPermissions: EditTransferableNext,
                EveryOnePermissions: (uint)(Mask.Copy | Mask.Export),
                GroupPermissions: (uint)Mask.Modify)]),
        // The pin's missing `else` at 1644: an item that is not transferable and
        // not the viewer's falls out of the method, so there is no add and no reply.
        new(
            "copy-another-agent-s-item-without-transfer",
            [new(81, Other.ToString(), EditItemB.ToString(), EditFolderA.ToString(), "A Copy")],
            [new(
                EditItemB.ToString(), Other.ToString(), Other.ToString(), "Theirs",
                AssetId: EditAsset.ToString(),
                CurrentPermissions: FullPerm & ~(uint)Mask.Transfer)]),
        // 1607-1611: `GetItem` answered null, the pin logs one line and falls out.
        new(
            "copy-a-source-the-service-has-nothing-for",
            [new(82, Sender.ToString(), EditItemA.ToString(), EditFolderA.ToString(), "A Copy")],
            []),
        // `AddInventoryItem` refused twice, so 1779-1785 raises the dialog module's
        // alert and sends no create-update. The two `addItem` calls are 616 and
        // 652 and the `folderForType` between them is 629, reached because
        // `Enum.IsDefined(typeof(FolderType), (sbyte)6)` holds.
        new(
            "copy-the-service-refuses-the-add",
            [new(83, Sender.ToString(), EditItemA.ToString(), EditFolderA.ToString(), "A Copy")],
            [new(EditItemA.ToString(), Sender.ToString(), Sender.ToString(), "Source", AssetId: EditAsset.ToString())],
            RefuseAdd: true),
        // A nil folder id, which 616's `IsNotZero` refuses before the add: the
        // fallback resolves one (628-636) and the copy lands there. 658's test is
        // false because the original folder was nil, so no `ChangePlacement` packets
        // and no placement alert — the reply carries the folder the item actually
        // went to and not the one the packet named.
        new(
            "copy-into-a-nil-folder",
            [new(84, Sender.ToString(), EditItemA.ToString(), NoUuid, "A Copy")],
            [new(EditItemA.ToString(), Sender.ToString(), Sender.ToString(), "Source", AssetId: EditAsset.ToString())]),
        // Two blocks in one packet: the handler raises the event per block
        // (10517-10522), so both are copied in packet order and each reply carries
        // its own callback id.
        new(
            "copy-two-blocks",
            [
                new(85, Sender.ToString(), EditItemA.ToString(), EditFolderA.ToString(), "First"),
                new(86, Sender.ToString(), EditItemB.ToString(), EditFolderB.ToString(), "Second"),
            ],
            [
                new(EditItemA.ToString(), Sender.ToString(), Sender.ToString(), "Source", AssetId: EditAsset.ToString()),
                new(EditItemB.ToString(), Sender.ToString(), Sender.ToString(), "Second", AssetId: EditAsset.ToString()),
            ]),
        // 1599-1601: the library first. The row is there and the agent's own
        // inventory has nothing for it, so `calls` carries no `getItem` at all —
        // and because 1613's copy test sits inside the `item is null` block, a
        // library row is copied whatever its current permissions say. The packet
        // names the viewer, so 1620 is true and the arm is the source's own masks.
        //
        // The row's owner and creator are the library's own uuid and not an
        // agent's, for the reason `EditLibraryOwner` records: Ferroan's library
        // reader stamps both with that uuid and reads no creator key from the
        // tree, so a row created by anybody else is not representable there. Its
        // description is spelled out rather than left at the empty default for
        // the same reason — Ferroan's reader falls back to the row's name when
        // the tree carries no description, and the empty string has to survive
        // the archive rather than depend on which side spells it.
        //
        // `GroupPermissions` is spelled out at `BasePermissions` because that is
        // what the pin's own reader gives a row: `LibraryService.ReadItemFromConfig`
        // (`Source/OpenSim.Services.InventoryService/LibraryService.cs` 213) reads
        // the tree's `basePermissions` key into `GroupPermissions`, so no tree
        // produces a row whose group mask differs from its base mask. The default
        // of 0 would be a row the pin's reader cannot have read, and Ferroan's
        // reader (`crates/ferroan-services/src/library.rs` 392-394, the same
        // quirk) would then answer a different group mask from the recorded one.
        new(
            "copy-a-library-row",
            [new(87, Sender.ToString(), EditLibraryItem.ToString(), EditFolderB.ToString(), "A Library Copy")],
            [],
            LibraryOwner: EditLibraryOwner,
            Library: new(
                EditLibraryItem.ToString(), EditLibraryOwner, EditLibraryOwner, "Library Row",
                Description: "A Library Row", AssetId: EditAsset.ToString(),
                CurrentPermissions: FullPerm & ~(uint)Mask.Copy,
                GroupPermissions: FullPerm)),
        // 1621-1623: the packet names the library root's owner and not the viewer,
        // and the arm is still the source's own. The row has neither the copy bit
        // nor the transfer bit, so 1634 is never reached and this is the row that
        // tells the library-owner clause apart from the transfer test.
        //
        // `GroupPermissions` at `BasePermissions` for the reason
        // `copy-a-library-row` records: 213 reads the tree's `basePermissions`
        // key into the group mask.
        new(
            "copy-a-library-row-of-another-agent",
            [new(88, EditLibraryOwner, EditLibraryItem.ToString(), EditFolderB.ToString(), "A Library Copy")],
            [],
            LibraryOwner: EditLibraryOwner,
            Library: new(
                EditLibraryItem.ToString(), EditLibraryOwner, EditLibraryOwner, "Library Row",
                Description: "A Library Row", AssetId: EditAsset.ToString(),
                CurrentPermissions: FullPerm & ~(uint)(Mask.Copy | Mask.Transfer),
                GroupPermissions: FullPerm)),
        // Q941: the copy road's 661 fallback, recorded beside the link's for the
        // review's FIX 6. The packet's folder is `EditFolderA` and 616's add is
        // refused once, so the fallback walks; 628's test then holds — the stored
        // row's asset type is `AssetType.Object` (6) and `FolderType` declares a 6 —
        // and the fallback is 629's folder-for-type, the "objects" folder
        // `EditFolderForType` builds, and not the root a link with
        // `AssetType.Link` (24, which `FolderType` declares no) lands in. 658's
        // `originalFolder.IsNotZero()` holds on the packet's own folder and
        // `ChangePlacement` (674-688) tells the viewer where the item landed ahead
        // of 1777's reply, whose callback id is the block's own.
        //
        // The stored row's description is spelled out rather than left at the empty
        // default because 1627 copies it onto the new item: the bulk element's
        // `Description` is then the closed-tag form, which is the other half of
        // what `link-the-first-add-is-refused` records — that case's item carries no
        // description and its element holds 13683's empty-string spelling. The two
        // recordings between them witness both branches of the writer's string form.
        new(
            "copy-the-first-add-is-refused",
            [new(89, Sender.ToString(), EditItemA.ToString(), EditFolderA.ToString(), "A Moved Copy")],
            [new(EditItemA.ToString(), Sender.ToString(), Sender.ToString(), "Source",
                Description: "a description", AssetId: EditAsset.ToString())],
            RefuseFirstAdd: true),
    ];

    static readonly LinkCase[] Links =
    [
        // A new item, and the shape a link has: the linked item's id in the **asset**
        // id slot (1839, and the `<remarks>` at 1791-1793), the packet's type and
        // inventory type, no flags, and five masks the pin sets to `All | Export`
        // four times and `All` once. The creator is the linking agent's own id and
        // the creator data is empty (1838, 1840). The transaction id is non-zero and
        // is carried to the scene method (10434) and read by nothing.
        new(
            "link-a-new-item",
            21, EditFolderB.ToString(), EditItemC.ToString(),
            (sbyte)AssetType.Link, (sbyte)InventoryType.Object,
            "Jacket", Description: "an outfit piece", TransactionId: EditGroup.ToString()),
        // 1812-1813: the create gate refused, so nothing is added and nothing is
        // answered. The rig subscribes the hub's handler rather than registering a
        // `PermissionsModule`, so what is recorded is the gate's effect.
        new(
            "link-refused-by-the-create-gate",
            22, EditFolderB.ToString(), EditItemC.ToString(),
            (sbyte)AssetType.Link, (sbyte)InventoryType.Object, "Jacket",
            AllowCreate: false),
        // 1815 and 1844-1847: no presence for the linking agent, so the method logs
        // and falls out. The packet is refused before any folder is read, because
        // 1817-1835's duplicate-link check is commented out at the pin.
        new(
            "link-with-no-presence",
            23, EditFolderB.ToString(), EditItemC.ToString(),
            (sbyte)AssetType.Link, (sbyte)InventoryType.Object, "Jacket",
            Present: false),
        // 1772-1774: an animation set. `AnimationSet.enforceItemPermitions(item,
        // true)` (`Source/OpenSim.Framework/AnimationSet.cs` 59-85) takes the base
        // and current masks down to `createBasePermitions` (39, `All` = 581632,
        // which carries no export bit), the next-owner mask down to
        // `createNextPermitions` (40, `Copy | Modify` = 49152) and clears the group
        // and everyone masks. The three are `&=` and not assignments, so a mask the
        // caller built narrower than those stays narrower.
        new(
            "link-an-animation-set",
            24, EditFolderB.ToString(), EditItemC.ToString(),
            (sbyte)AssetType.Object, (sbyte)CustomInventoryType.AnimationSet, "An Outfit"),
        // 616's `IsNotZero` refuses a nil folder before the first add, so the order
        // starts at the fallback and carries no first `addItem`. `AssetType.Link` is
        // 24 and `FolderType` declares no 24, so 628's `Enum.IsDefined` is false and
        // 639's root folder is the one the item lands in — no `folderForType`
        // entry appears. 658's test is then false, because the original folder was
        // nil, so there is no `ChangePlacement` and no placement alert; the reply
        // carries the root folder and not the nil one the packet named.
        new(
            "link-into-a-nil-folder",
            25, NoUuid, EditItemC.ToString(),
            (sbyte)AssetType.Link, (sbyte)InventoryType.Object, "Jacket In The Root"),
        // 616's add is refused on this case's first call, so the item walks the
        // fallback and 652's second add takes it; 658's test holds because the
        // packet named a folder, and `ChangePlacement` (674-688) runs against a
        // presence that is installed and active. The three viewer messages are 681's
        // remove, 682's bulk update — the array overload at 13618 and not the
        // single-node one at 2843 the give's rows reach — and 686's alert, whose
        // text carries the name 680's parent folder answers. The create-update at
        // 1777 follows, and its folder is the root the fallback chose and not
        // `EditFolderB`, which is the fact 658-662 exists to tell the viewer.
        new(
            "link-the-first-add-is-refused",
            26, EditFolderB.ToString(), EditItemC.ToString(),
            (sbyte)AssetType.Link, (sbyte)InventoryType.Object, "Jacket Moved To The Root",
            RefuseFirstAdd: true),
        // 1812's gate answered by the shipped rule and not by a handler this file
        // wrote. `DefaultPermissionsModule` is configured with `allowed_script_creators
        // = Administrators`, so 2483-2485's LSL clause runs and asks `IsAdministrator`,
        // which with `allow_grid_gods = true` reaches 648-652 and reads the linker's
        // own `GodController.UserLevel`. The presence is built with no user account, so
        // that level is 0 (`ScenePresence.cs` 1208-1218) and the answer is false: an
        // ordinary, present, non-administrator user creating an LSL item. The gate
        // returns at 1813, so nothing is written, nothing is delivered and no callback
        // id is answered — the four recorded sequences are empty, and a replay
        // compares them as empty instead of asserting a divergence.
        new(
            "link-lsl-creation-restricted-to-administrators",
            27, EditFolderB.ToString(), EditItemC.ToString(),
            (sbyte)AssetType.Link, (sbyte)InventoryType.LSL, "An LSL Script",
            ScriptCreatorsAreAdminsOnly: true),
    ];

    /// <summary>
    /// Q948 (P5.117): one create-item request — the eleven arguments
    /// <c>LLClientView.HandleCreateInventoryItem</c> (10411-10427) raises
    /// <c>BasicInventoryAccessModule.CreateNewInventoryItem</c> (162-302) with — and
    /// the answers the rig's fakes give.
    ///
    /// <c>CreationDate</c> null stands for the decoder's own
    /// <c>Util.UnixTimeSinceEpoch()</c> at 10426, which is what a viewer's packet
    /// reaches the module with; a value stands for a date the case names, and
    /// witnesses 1769's pass-through into the item instead.
    ///
    /// The four folder answers describe the row <c>GetFolder</c> (173) gives: present
    /// and owned by the caller, missing (so 177's <c>GetFolderForType</c> fallback
    /// runs when <c>invType</c> is a defined <c>FolderType</c>), or present but owned
    /// by somebody else (so 182-184's owner test refuses). <c>FolderType</c> is
    /// recorded so a case can seat a row of any type, including the zero one.
    ///
    /// <c>StoreAnswer</c> is what the asset service's <c>Store</c> answers a
    /// landmark's asset with, spelled as the connector's own outcomes
    /// (<c>AssetServicesConnector.cs</c> 314-374): <c>keep</c> echoes the drawn id,
    /// <c>replace</c> answers with another UUID and so rewrites the asset's id at
    /// 366-373 — which moves <c>FullID</c> as well, because <c>AssetMetadata.ID</c>'s
    /// setter keeps the two in step — and <c>empty</c> is an empty or zero answer
    /// (362-364), which is also what the connector's own catch at 353-360 ends in.
    /// <c>Store</c> never throws out of the connector, so no case makes it.
    ///
    /// The three fields below say how the add at 616 is answered, and each is a
    /// different road out of <c>Scene.AddInventoryItem</c> (614-672) rather than a
    /// degree of the same one. <c>AddRefusals</c> counts adds the rig answers
    /// <c>false</c>, which is the only road to 625's fallback and a second add at
    /// 652. <c>AddThrows</c> throws out of the rig's fake, which stands for a
    /// service nothing reaches. <c>AddReply</c> (Q948 review FIX 2) answers over
    /// the wire through the pin's own <c>XInventoryServicesConnector</c> and a
    /// loopback listener in place of the service's other end, so that 836's status
    /// check, 841's parse and 847's rethrow are the connector's and not a double's:
    /// <c>refused</c> is a 200 carrying <c>RESULT False</c>, which 841 parses and
    /// <c>CheckReturn</c> (131-146) reads as the same false the rig gives;
    /// <c>unavailable</c> is a 503, which 836 throws on before a byte is read; and
    /// <c>malformed</c> is a 200 under a nonzero length carrying a document the
    /// reader cannot parse, which the stream overload of <c>ParseXmlResponse</c>
    /// (537-545, no <c>catch</c>) throws on and 847 rethrows. The two failures are
    /// the ones the review names against the false reply, because a replay that
    /// folded either into a refusal would walk 625's fallback and reach 1781's
    /// alert, which the pin never does.
    /// </summary>
    record CreateCase(
        string Name,
        sbyte InvType = (sbyte)InventoryType.Object,
        sbyte Type = (sbyte)AssetType.Object,
        string ItemName = "A Created Item",
        string Description = "a description",
        uint NextOwnerMask = FullPerm,
        int? CreationDate = CreateFixedDate,
        string FolderId = CreateFolderId,
        string TransactionId = NoUuid,
        uint CallbackId = 71,
        bool Present = true,
        bool AllowCreate = true,
        bool ScriptCreatorsAreAdminsOnly = false,
        bool FolderMissing = false,
        bool FolderOwnedByOther = false,
        short FolderType = (short)FolderType.Object,
        string FolderName = "the named folder",
        int AddRefusals = 0,
        bool NoFallbackFolder = false,
        bool AddThrows = false,
        string AddReply = "",
        string StoreAnswer = "keep",
        bool EnvironmentModule = false,
        string EnvironmentAssetId = CreateEnvironmentAssetId,
        byte SubType = 0);

    static readonly CreateCase[] Creates =
    [
        // The plain road, and the shape every other case is read against: the folder
        // the packet names is present and owned by the caller, so 173's read answers
        // and neither 177's fallback nor 182-184's refusal runs; the add is accepted,
        // so 1777's create-update is the reply and the callback id is the packet's.
        // The asset id is `UUID.Zero` (291), the two masks the module sets four times
        // are `AllAndExport` (0x9e000) and the every-one and group masks are the two
        // zeros at 201-202, and the flags are the zero at 203 because no arm of 224's
        // switch ran.
        new("create-an-object"),
        // 260-269: a notecard's asset id is `Constants.EmptyNotecardID` (78), named at
        // 264, and not a zero, and the item's asset type is the packet's own.
        new(
            "create-a-notecard",
            (sbyte)InventoryType.Notecard, (sbyte)AssetType.Notecard, "A Blank Page"),
        // 270-279: a material's asset id is `Constants.DefaultMaterialID` (82), named at
        // 274. The
        // arm sets no flags, so a subtype the packet carried is dropped here and not
        // kept as 228's settings arm keeps it.
        new(
            "create-a-material",
            (sbyte)InventoryType.Material, (sbyte)AssetType.Material, "A Surface",
            SubType: 3),
        // 281-284: clothing and bodypart are the two arms that keep the packet's
        // subtype, at 203's zero and 283's `flags = subType`. This is the clothing
        // half of that pair; the bodypart half is the next case.
        new(
            "create-clothing-keeps-its-subtype",
            (sbyte)InventoryType.Wearable, (sbyte)AssetType.Clothing, "A Jacket",
            SubType: 7),
        new(
            "create-a-bodypart-keeps-its-subtype",
            (sbyte)InventoryType.Wearable, (sbyte)AssetType.Bodypart, "A Left Arm",
            SubType: 9),
        // 205-223: the landmark branch. `GenerateLandmark` (304-313) formats the
        // region's own id, the presence's absolute position and its region handle
        // with the invariant culture, `osUTF8.GetASCIIBytes` turns the text into the
        // asset's data at 208, and 214-215 store it while 218 reads `asset.FullID`
        // and `asset.Type` back. The two masks are the landmark's own: the group mask is
        // `AllAndExport` and the every-one mask is `AllAndExport` without `Modify`
        // (211-212). `prefix` and `suffix` are both empty at 305-306, so the name and
        // the description reach the item unchanged.
        new(
            "create-a-landmark",
            (sbyte)InventoryType.Landmark, (sbyte)AssetType.Landmark, "Home"),
        // The same branch, with the asset service answering the store with another
        // UUID. `AssetServicesConnector.Store` rewrites the asset's id at 366-373 and
        // `AssetMetadata.ID`'s setter (`Source/OpenSim.Framework/AssetBase.cs`
        // 321-330) parses that value into `m_fullid` at 325 as well as into `m_id`, so
        // 218's `asset.FullID` reads the answer and **not** the id `CreateAsset` drew
        // at `Scene.Inventory.cs` 1652. This is the case that tells the two apart: the
        // item's asset id is the fixture's replacement and the stored asset says the
        // id the item was given is not the one that was drawn.
        new(
            "create-a-landmark-whose-store-answers-with-another-uuid",
            (sbyte)InventoryType.Landmark, (sbyte)AssetType.Landmark, "A Moved Home",
            StoreAnswer: "replace"),
        // The same branch with an empty answer, which is 362-364's spelling of a
        // server that answered nothing and of the connector's own catch at 353-360.
        // The asset's id is left as `Store`'s first branch set it at 320-338 — the
        // drawn one — so the item carries the drawn id and the recorded asset says so.
        // A replay that took the store's answer as the item's asset id would differ
        // here and in the case above.
        new(
            "create-a-landmark-whose-store-answers-with-nothing",
            (sbyte)InventoryType.Landmark, (sbyte)AssetType.Landmark, "A Nowhere Home",
            StoreAnswer: "empty"),
        // 226-246: the settings arm. The flags are the packet's subtype (228) and the
        // asset id is the environment module's own default (232).
        new(
            "create-a-settings-item",
            (sbyte)InventoryType.Settings, (sbyte)AssetType.Settings, "Water",
            EnvironmentModule: true, SubType: 4),
        // 230-231: no environment module is registered, so the arm returns before
        // reading an asset and before any write. The recording is empty, and so is
        // the next case's — the two are told apart by the module's presence and not
        // by anything the viewer was sent.
        new(
            "create-a-settings-item-with-no-environment-module",
            (sbyte)InventoryType.Settings, (sbyte)AssetType.Settings, "Water"),
        // 233-238: the module answers a zero asset, so 235-237 log and return. No
        // write, no reply.
        new(
            "create-a-settings-item-whose-default-asset-is-nil",
            (sbyte)InventoryType.Settings, (sbyte)AssetType.Settings, "Water",
            EnvironmentModule: true, EnvironmentAssetId: NoUuid),
        // 247-259: a script. `GetDefaultScriptAsset` (`Scene.Inventory.cs` 211-231)
        // takes the packet's subtype as the compile target and, with no script engine
        // registered, `AnyEngineAcceptsCompileTarget` (215) is false, so the
        // target falls back to unspecified and 217's `WithTarget` clears the subtype
        // byte off the flags: the item's asset id is `Constants.DefaultScriptID` (73)
        // and its flags are zero although the packet asked for Lua.
        new(
            "create-a-script",
            (sbyte)InventoryType.LSL, (sbyte)AssetType.LSLText, "A Script",
            SubType: 1),
        // 170-171: the create gate refused by the shipped rule and not by a handler
        // this file wrote. `DefaultPermissionsModule` with `allowed_script_creators =
        // Administrators` and `allow_grid_gods = true` runs `CanCreateUserInventory`
        // (`PermissionsModule.cs` 2478-2488), whose LSL clause asks whether the
        // caller is an administrator; the presence is built with no user account, so
        // its `GodController.UserLevel` is 0 (`ScenePresence.cs` 1208-1218) and the
        // answer is false. The gate returns at 171, so **173's folder read is never
        // reached** and the four recorded sequences are empty.
        new(
            "create-a-script-restricted-to-administrators",
            (sbyte)InventoryType.LSL, (sbyte)AssetType.LSLText, "A Script",
            ScriptCreatorsAreAdminsOnly: true),
        // 170-171 with the rig's own handler instead of the shipped rule, for the
        // road a region with no permissions module takes: the hub answers false and
        // nothing at all happens, not even the read.
        new(
            "create-refused-by-the-create-gate",
            (sbyte)InventoryType.Object, (sbyte)AssetType.Object, "An Object",
            AllowCreate: false),
        // 199-302 with no presence: 173's read is spent first and 182-184's tests
        // pass, then 199's `TryGetScenePresence` fails and 297-301 log. The order is
        // the evidence — a replay that checked for the presence before reading the
        // folder would record one call and not two.
        new(
            "create-with-no-presence",
            (sbyte)InventoryType.Object, (sbyte)AssetType.Object, "An Object",
            Present: false),
        // 182-184: the folder is the caller's but belongs to somebody else, so the
        // method returns. 177's fallback does not run, because the row is not null,
        // and this is the case that tells the owner test apart from the missing-folder
        // test below.
        new(
            "create-in-a-folder-owned-by-another-agent",
            (sbyte)InventoryType.Object, (sbyte)AssetType.Object, "An Object",
            FolderOwnedByOther: true),
        // 173-180: the folder is missing and `invType` is a defined `FolderType`, so
        // 177's `GetFolderForType` runs and answers. The item's own folder is still
        // the one the packet named — 177's result is used for the owner test and for
        // nothing else — and `Scene.AddInventoryItem` (614-671) accepts it because
        // its folder is not nil.
        new(
            "create-in-a-missing-folder",
            (sbyte)InventoryType.Object, (sbyte)AssetType.Object, "An Object",
            FolderMissing: true),
        // 177-180 with an `invType` `FolderType` declares no member of: `Wearable` is
        // 18 and the enum above stops at 16, so `Enum.IsDefined` is false, the
        // fallback does not run and 181's null test refuses. Two calls and silence.
        new(
            "create-in-a-missing-folder-of-an-undefined-type",
            (sbyte)InventoryType.Wearable, (sbyte)AssetType.Object, "An Attachment",
            FolderMissing: true),
        // 616's first add is refused, so `Scene.AddInventoryItem` walks its fallback:
        // `AssetType.Object` is 6 and `FolderType` declares 6, so 628's
        // `Enum.IsDefined` is true and 629's `GetFolderForType` runs and answers;
        // 652's second add takes the item and 658-662's `ChangePlacement` runs against
        // the installed presence. The item therefore lands in `ObjectFolder` and not
        // in the folder the packet named, and 1779-1785's alert is **not** sent: the
        // add succeeded on the fallback. The three viewer messages are 681's remove,
        // 682's bulk update and 686's alert, whose text carries 680's parent folder
        // name. `EditFolderForType` and `EditRootFolder` are the link block's two
        // fakes and answer as they do there, so the call strings are comparable.
        new(
            "create-the-first-add-is-refused",
            (sbyte)InventoryType.Object, (sbyte)AssetType.Object, "An Object",
            AddRefusals: 1),
        // 1779-1785: the add is refused *and* the fallback finds no folder, which is
        // the only road to the dialog module's alert. `NoFallbackFolder` makes the
        // rig's two folder fakes answer null, so 628's type folder is null, 639's root
        // folder is null and 646-648 log and return false; 1775's test then fails and
        // 1781 sends "Failed to create item". Both lookups are still recorded, because
        // they ran.
        new(
            "create-the-add-is-refused-and-no-folder-is-found",
            (sbyte)InventoryType.Object, (sbyte)AssetType.Object, "An Object",
            AddRefusals: 1, NoFallbackFolder: true),
        // The pin's connector catches nothing (`XInventoryServicesConnector.cs`
        // 448-485), so a write that throws escapes 616 and out of 1777's caller. The
        // throw is the point: `threw` says the run ended at the add and not at the
        // reply, and `calls` stops where it stopped.
        new(
            "create-the-add-throws",
            (sbyte)InventoryType.Object, (sbyte)AssetType.Object, "An Object",
            AddThrows: true),
        // Q948 review FIX 2, and the case the other two are read against. The false
        // arrives over the wire and through the pin's own connector instead of out
        // of the rig's fake, so 841 parses it and `CheckReturn` (131-146) reads
        // `RESULT False` as the false 616 hands 617's test. `NoFallbackFolder`
        // makes the road the same one `create-the-add-is-refused-and-no-folder-is-
        // found` walks with the rig's fake — 628-629's type folder null, 639's root
        // null, 646-648's log and return false, then 1775's test and 1781's alert —
        // so the only difference between the two recordings is where the false
        // came from, and that difference is the evidence. One add and one
        // connection: 616's, because the fallback found no folder to place it in.
        new(
            "create-the-add-is-refused-over-the-wire",
            (sbyte)InventoryType.Object, (sbyte)AssetType.Object, "An Object",
            AddReply: "refused", NoFallbackFolder: true),
        // 836's `EnsureSuccessStatusCode` on a status that is not a success, which
        // escapes before 838's length gate is reached and so before a byte of the
        // body is read. Nothing between 847 and 1777's caller catches: the
        // connector's own catch logs and rethrows, `Scene.AddInventoryItem` has no
        // `try`, and 1774-1786's `if` is bare, so the throw leaves the packet
        // handler and the creator is told nothing at all — no 1777 reply and no
        // 1781 alert. `calls` stops at the add, which is what tells this case apart
        // from the refusal above: the same false would have walked 625's fallback.
        new(
            "create-the-add-answers-503-over-the-wire",
            (sbyte)InventoryType.Object, (sbyte)AssetType.Object, "An Object",
            AddReply: "unavailable"),
        // 838's gate open — a 200 under a nonzero length — and 841's
        // `ParseXmlResponse(Stream)` (537-545) throwing on a document that stops
        // inside its own element. The stream overload has no `catch`, unlike the
        // string overload at 509-526, so the `XmlException` reaches 847 and 847
        // rethrows it. This is the road the review names against the refusal:
        // folded into a `false` it would walk the fallback and raise 1781's alert,
        // and the pin raises neither. The body is the truncated document
        // `fixtures/http`'s `move-truncated` already witnessed throwing through the
        // same overload, read here through the add and not the move.
        new(
            "create-the-add-answers-malformed-xml-over-the-wire",
            (sbyte)InventoryType.Object, (sbyte)AssetType.Object, "An Object",
            AddReply: "malformed"),
        // 1772-1774: an animation set. `AnimationSet.enforceItemPermitions(item, true)`
        // (`Source/OpenSim.Framework/AnimationSet.cs` 59-85) takes the base and current
        // masks down to `createBasePermitions` (39, `All` = 581632, which carries no
        // export bit), the next-owner mask down to `createNextPermitions` (40,
        // `Copy | Modify` = 49152) and clears the group and every-one masks. The three
        // are `&=` and not assignments, so a mask the caller built narrower than those
        // stays narrower — and this case's next-owner mask is `FullPerm`, wider than
        // 49152, so the narrowing is visible.
        new(
            "create-an-animation-set",
            (sbyte)CustomInventoryType.AnimationSet, (sbyte)AssetType.Object, "An Outfit"),
        // 185-197: a non-zero transaction id, and no `AgentTransactionsModule` on the
        // scene, so 189-190's test is false and the method falls through to 199. The
        // transaction is carried to the scene method and read by nothing, which is the
        // fact this case records.
        new(
            "create-with-a-transaction-id",
            (sbyte)InventoryType.Object, (sbyte)AssetType.Object, "An Object",
            TransactionId: CreateTransactionId),
        // 1769's pass-through with the decoder's own clock instead of a date the case
        // names: `creationDate` is null in the recording and `creationDateIsNow` is
        // true, which is what 10426's `Util.UnixTimeSinceEpoch()` leaves behind.
        new(
            "create-with-the-decoders-own-creation-date",
            (sbyte)InventoryType.Object, (sbyte)AssetType.Object, "An Object",
            CreationDate: null),
    ];

    /// <summary>
    /// Q948: one of the viewer's four folder packets, which
    /// <c>LLClientView</c>'s decoders (10372-10477) raise on the scene's four public
    /// handlers (<c>Scene.PacketHandlers.cs</c> 639-735). <c>Op</c> names which one.
    ///
    /// The three row answers describe what <c>GetFolder</c> gives the update and move
    /// handlers: a row present and owned by the caller, a row missing (so neither
    /// handler writes), or a row of type zero — the folder the zero-type case asks
    /// about, which <c>FolderType</c> spells as its <c>Texture</c> member and which no
    /// handler reads, so it is carried through the read and the write unchanged.
    /// </summary>
    record FolderCase(
        string Name,
        string Op,
        string FolderId = CreateStoredId,
        string ParentId = CreateStoredParentId,
        ushort Type = (ushort)FolderType.Object,
        string Label = "A Renamed Folder",
        bool RowMissing = false,
        bool RowOwnedByOther = false,
        short RowType = (short)FolderType.Object,
        string RowName = "the stored folder",
        string RowParentId = CreateParentId,
        bool WriteRefused = false,
        bool WriteThrows = false);

    static readonly FolderCase[] Folders =
    [
        // 639-649: the create handler builds the row at 642 from the packet's own five
        // fields — the id, the name, the caller's agent id, the type widened to a
        // short and the parent — with version 1, and hands it straight to
        // `AddFolder` at 643. There is no read and no reply: the only answer a refusal gets
        // is 645's log line.
        new("create-a-folder", "create",
            FolderId: CreateFolderId, ParentId: CreateParentId,
            Type: (ushort)FolderType.Object, Label: "A New Folder"),
        // The zero type. `FolderType` declares no member spelled zero — its lowest is
        // `Texture = 0` — so a packet carrying 0 is a defined type at the pin and the
        // handler widens it to a short and stores it without comment. The recording
        // carries the 0 in and the 0 out, which is the whole of what the handler does
        // with it.
        new("create-a-folder-of-type-zero", "create",
            FolderId: CreateFolderId, ParentId: CreateParentId,
            Type: 0, Label: "A Zero Folder"),
        // 643-648: the service refuses, so 645 logs a warning and the handler ends.
        // No alert reaches the viewer and no second call is made.
        new("create-a-folder-the-service-refuses", "create",
            FolderId: CreateFolderId, ParentId: CreateParentId,
            Type: (ushort)FolderType.Object, Label: "A Refused Folder", WriteRefused: true),
        // The connector catches nothing (`XInventoryServicesConnector.cs` 344-358), so
        // a write that throws escapes 643 and out of the handler. `LLClientView`'s
        // create-folder decoder does not loop (10372-10380), so there is nothing
        // behind the throw.
        new("create-a-folder-that-throws", "create",
            FolderId: CreateFolderId, ParentId: CreateParentId,
            Type: (ushort)FolderType.Object, Label: "A Throwing Folder", WriteThrows: true),
        // 660-679: the update handler reads the row, overwrites its name, type and
        // parent in place and hands the same object back to `UpdateFolder`. The
        // recording carries the row as the write was given it, so the three fields the
        // packet named are the packet's and the id, the owner and the version are the
        // stored row's. The packet's parent is not the stored row's, so the write shows
        // all three changed and not a parent the row already had.
        new("update-a-folder", "update",
            Type: (ushort)FolderType.Landmark, Label: "Renamed", ParentId: CreateStoredParentId),
        // 667's null test: no row, so no write at all. The read is the only call.
        new("update-a-folder-that-is-missing", "update",
            Type: (ushort)FolderType.Landmark, Label: "Renamed", RowMissing: true),
        // The stored row's own type is zero, which the packet's type replaces at 670.
        // This is the zero-type folder on the update road: the read carries the 0 and
        // the write does not, because 668 overwrites it.
        new("update-a-folder-stored-with-type-zero", "update",
            Type: (ushort)FolderType.Landmark, Label: "Renamed", RowType: 0),
        // 672-677: the service refuses, so 674 logs an error. The row was still read
        // and still mutated, and the recording carries the mutated row because the
        // handler handed it to the write.
        new("update-a-folder-the-service-refuses", "update",
            Type: (ushort)FolderType.Landmark, Label: "Renamed", WriteRefused: true),
        // 681-696: the move handler reads the row, sets its parent at 686 and calls
        // `MoveFolder` at 687. A refusal logs 688's warning; a row that is missing logs
        // 694's and writes nothing, which is the case below.
        new("move-a-folder", "move", ParentId: CreateStoredParentId),
        new("move-a-folder-that-is-missing", "move", ParentId: CreateStoredParentId, RowMissing: true),
        new("move-a-folder-the-service-refuses", "move", ParentId: CreateStoredParentId, WriteRefused: true),
        // 703-718 and 720-735: the purge handler hands the work to
        // `Util.FireAndForget`, whose default is `QueueUserWorkItem` (`Util.cs`
        // 193-194), so `PurgeFolder` runs on a pool thread and the handler has already
        // returned. The rig waits for the call and records `purged`, which is whether
        // it landed at all; the row is built by 722 with the folder's id and the
        // caller's agent id and nothing else.
        new("purge-a-folder", "purge"),
        new("purge-a-folder-the-service-refuses", "purge", WriteRefused: true),
        // 732-734: `PurgeFolderAsync` catches, so a throw here is a log line and not
        // an escape. The handler's own 715-717 catch is never reached, because the
        // work is on another thread by then.
        new("purge-a-folder-that-throws", "purge", WriteThrows: true),
    ];

    /// <summary>The run's start in unix seconds, for the creation date check.</summary>
    static readonly int Now = (int)DateTimeOffset.UtcNow.ToUnixTimeSeconds();

    static int Main(string[] args)
    {
        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine("usage: GiveOracle generate|verify <directory> --revision <40 hex>");
            return 2;
        }
        string path = Path.GetFullPath(Path.Combine(args[1], "cases.json"));
        Directory.SetCurrentDirectory(AppContext.BaseDirectory); // ScenePresenceAnimator loads data/avataranimations.xml.
        var rows = Cases.Select(input => new { input, expected = Observe(input) }).ToArray();
        var responseRows = Responses.Select(input => new { input, expected = ObserveResponse(input) }).ToArray();
        // Q854: the viewer's own inventory moves. These run before the JSON is
        // built because their elements go through the same real
        // `EventQueueGetModule`, and `Crc()` below counts the elements it has
        // seen: a move element the CRC check did not cover would leave
        // `crc.element.elements` short of the recording's own elements.
        var moveRows = Moves.Select(input => new { input, expected = ObserveMove(input) }).ToArray();
        // Q855: the viewer's own inventory removals. Neither scene method sends
        // the viewer anything, so these leave `Crc()` below untouched.
        var removeRows = Removals.Select(input => new { input, expected = ObserveRemove(input) }).ToArray();
        // Q912: the viewer's own edits to items it already has. These answer
        // `Rig.RecordElements` false and so enqueue no element, which leaves
        // `Crc()` below counting exactly what it counted before Q912.
        var updateRows = Updates.Select(input => new { input, expected = ObserveUpdate(input) }).ToArray();
        var copyRows = Copies.Select(input => new { input, expected = ObserveCopy(input) }).ToArray();
        var linkRows = Links.Select(input => new { input, expected = ObserveLink(input) }).ToArray();
        // Q948: the viewer's own creates and the viewer's own folder packets. Neither
        // enqueues an element — a create's reply is 1777's
        // `SendInventoryItemCreateUpdate`, which the rig intercepts at the viewer
        // boundary, and `Scene.ChangePlacement`'s 682 bulk update goes to the array
        // overload at 13618, which records a call and nothing else — so these leave
        // `Crc()` below counting exactly what it counted before Q948.
        //
        // Q948 review FIX 2 gives three of them a real HTTP client. The create rows
        // run after every other block, so the shared handler is built here and not
        // in `WebUtil`'s static constructor: the call is the one
        // `MoveReplyCases.Run` (tools/http-oracle, 80) makes, and it says the
        // connector's client is configured by this oracle and not by whichever
        // first touch of `WebUtil` happened to initialise it. The four arguments
        // are `WebUtil.cs` 143's: no certificate chain check, no hostname check,
        // no proxy, and 16 connections per server.
        WebUtil.SetupHTTPClients(false, false, null, 16);
        var createRows = Creates.Select(input => new { input, expected = ObserveCreate(input) }).ToArray();
        var folderRows = Folders.Select(input => new { input, expected = ObserveFolder(input) }).ToArray();
        // Q948 review FIX 1: the category capability, which is the one block here
        // that hosts a `Caps` and a listener rather than invoking a scene method,
        // and so the one that opens and closes a socket per case. It runs last for
        // that reason and not for its position in the serialised object.
        var categoryRows = Categories.Select(input => new { input, expected = ObserveCategory(input) }).ToArray();
        var options = new JsonSerializerOptions { WriteIndented = true, PropertyNamingPolicy = JsonNamingPolicy.CamelCase };
        string json = JsonSerializer.Serialize(
                new
                {
                    revision = args[3],
                    // The pin's own field initialiser, read off a default
                    // EstateSettings and not off a case: every case sets
                    // ParentEstateID to EstateId before the run, so nothing
                    // else in this recording observes the value a stock
                    // region's outgoing instant message carries. The
                    // parameterless constructor is empty and the field's only
                    // other assignment is its property setter, so this is
                    // EstateSettings.cs 80's initialiser and not a derived one.
                    defaultParentEstateId = new EstateSettings().ParentEstateID,
                    enums = Enums(),
                    uuid = UuidBytes(),
                    crc = Crc(),
                    text = TextFieldCuts(),
                    fieldToString = FieldToStringCuts(),
                    bytesToString = BytesToStringCuts(),
                    cases = rows,
                    // Q665: the accept and decline arms' recordings, each an
                    // input case beside what the pinned module produced.
                    responses = responseRows,
                    // Q854: the viewer's own inventory moves, each an input case
                    // beside what the pinned scene produced.
                    moves = moveRows,
                    // Q855: the viewer's own inventory removals, each an input
                    // case beside what the pinned scene produced.
                    removals = removeRows,
                    // Q912: the viewer's own edits to items it already has, each an
                    // input case beside what the pinned scene produced. An update
                    // answers the viewer only when `sendUpdate` is set, which two of
                    // the landmark rules at 1041 and 1050 set outside the
                    // `NextPermissions != 0` block and nothing else does, so its
                    // recording is the calls, what the stored row became, the bulk
                    // updates the viewer was sent and whether a write threw.
                    updates = updateRows,
                    // Q912: the copies. Each row's `createUpdates` is the reply the
                    // viewer got, and its `callbackIds` are the block's own callback
                    // ids in packet order; `agentAlerts` carries 1781's text when the
                    // service refused the add.
                    copies = copyRows,
                    // Q912: the links. One case per packet, because 426's
                    // `InventoryBlock` is a `Single` and not a variable list.
                    links = linkRows,
                    // Q948: the viewer's own creates. Each row's `createUpdates` is
                    // the reply the viewer got and its `callbackIds` the callback id
                    // the packet carried; `agentAlerts` carries 1781's text when the
                    // add was refused and no folder was found; `storedAssets` carries
                    // the landmark's asset as the store left it; and `threw` says the
                    // run ended at the add and not at the reply.
                    creates = createRows,
                    // Q948: the viewer's own folder packets, one case per handler.
                    // `folders` are the rows the handlers handed to a write, in the
                    // order they were written, and `purged` says whether the purge's
                    // pool thread landed at all.
                    folders = folderRows,
                    // Q948 review FIX 1: the category capability, one case per road
                    // the pinned handler has. `posted` is the request's own bytes,
                    // `path` the cap path the bunch registered it under and
                    // `pathIsDrawn`/`pathVersion` what was drawn for it, `status`,
                    // `reason`, `headers` and `body` what went back over the wire,
                    // `calls` the two service reads in the order the handler made
                    // them and `folders` the row it handed to the add.
                    categories = categoryRows,
                    // Q854: the inventory events the pinned scene subscribes a
                    // client's, which is what tells the move packet's live
                    // handler from the flags packet's dead one.
                    inventorySubscriptions = InventorySubscriptions(),
                },
                options)
            .ReplaceLineEndings("\n") + "\n";
        if (args[0] == "generate")
        {
            Directory.CreateDirectory(Path.GetDirectoryName(path)!);
            File.WriteAllText(path, json);
        }
        else
        {
            if (!File.Exists(path))
            {
                Console.Error.WriteLine($"give: missing fixture {path}");
                return 1;
            }
            string stored = File.ReadAllText(path).ReplaceLineEndings("\n");
            if (stored != json)
            {
                try
                {
                    using var observation = JsonDocument.Parse(json);
                    using var fixture = JsonDocument.Parse(stored);
                    string field = Difference(observation.RootElement, fixture.RootElement, "fixture");
                    Console.Error.WriteLine($"give: fixture differs at {field ?? "formatting or property order"}");
                }
                catch (JsonException error)
                {
                    Console.Error.WriteLine($"give: invalid fixture JSON at line {error.LineNumber}, byte {error.BytePositionInLine}");
                }
                return 1;
            }
        }
        Console.WriteLine(
            $"give: {rows.Length} cases + {responseRows.Length} responses + {moveRows.Length} moves + {removeRows.Length} removals"
            + $" + {updateRows.Length} updates + {copyRows.Length} copies + {linkRows.Length} links"
            + $" + {createRows.Length} creates + {folderRows.Length} folders"
            + $" + {categoryRows.Length} categories {args[0]} passed");
        return 0;
    }

    static string Difference(JsonElement observed, JsonElement stored, string path)
    {
        if (observed.ValueKind != stored.ValueKind) return path;
        if (observed.ValueKind == JsonValueKind.Object)
        {
            foreach (var field in observed.EnumerateObject())
            {
                string key = $"{path}.{field.Name}";
                if (!stored.TryGetProperty(field.Name, out var value)) return key;
                if (Difference(field.Value, value, key) is { } difference) return difference;
            }
            foreach (var field in stored.EnumerateObject())
                if (!observed.TryGetProperty(field.Name, out _)) return $"{path}.{field.Name} (extra)";
            return null;
        }
        // Q855's `removals` is not among these: it was added before the case-naming
        // branch and a reader comparing a removal reads the path from the `deep
        // equals` fall-through below. Q912's three and Q948's two are, so a differing
        // update, copy, link, create or folder names its own case instead of reporting
        // the whole array.
        if (path is "fixture.cases" or "fixture.responses" or "fixture.moves"
            or "fixture.updates" or "fixture.copies" or "fixture.links"
            or "fixture.creates" or "fixture.folders")
        {
            string kind = path switch
            {
                "fixture.cases" => "case",
                "fixture.responses" => "response case",
                "fixture.moves" => "move case",
                "fixture.updates" => "update case",
                "fixture.copies" => "copy case",
                "fixture.links" => "link case",
                "fixture.creates" => "create case",
                _ => "folder case",
            };
            int index = 0;
            foreach (var row in observed.EnumerateArray())
            {
                string name = row.GetProperty("input").GetProperty("name").GetString();
                string key = $"{kind} {name}";
                if (index >= stored.GetArrayLength()) return $"{key} (missing)";
                if (Difference(row, stored[index++], key) is { } difference) return difference;
            }
            return index == stored.GetArrayLength() ? null : $"{path}[{index}] (extra)";
        }
        return JsonElement.DeepEquals(observed, stored) ? null : path;
    }

    /// <summary>
    /// The rig's scene, and the two fields the rig has to install by hand.
    ///
    /// A region builds its scene through the six-argument
    /// <c>Scene(regionInfo, circuitManager, simDataService, estateDataService,
    /// config, version)</c> (<c>OpenSimBase.cs</c> 831-835,
    /// <c>Scene.cs</c> 858), and that constructor sets
    /// <c>m_asyncInventorySender = new AsyncInventorySender(this);</c> (885).
    /// The rig derives from the one-argument <c>Scene(regInfo)</c> (1243), which
    /// does not, so the field is null and
    /// <c>SubscribeToClientInventoryEvents</c> (3670-3690) throws
    /// <c>ArgumentException: Delegate to an instance method cannot have null
    /// 'this'</c> at 3678, the one line in the method that reads a field rather
    /// than binding a method of <c>this</c>.
    ///
    /// <see cref="FixtureScene.SeedAsyncInventorySender"/> installs the field
    /// the way 885 does. That is scaffolding and not a change of behaviour:
    /// <c>AsyncInventorySender</c>'s constructor
    /// (<c>AsyncInventorySender.cs</c> 87-90) stores the scene and starts no
    /// thread, and nothing in this recording fetches inventory.
    ///
    /// <see cref="FixtureScene.SeedDialogModule"/> installs the second, 1702's,
    /// for the same reason and the same kind of cost: a Q912 row whose add the
    /// service refuses reaches 1781's alert, and the field is null on a scene
    /// built through the one-argument constructor. Its doc records that the rig
    /// does not call <c>SetModuleInterfaces</c>.
    /// </summary>
    sealed class FixtureScene(RegionInfo info, IConfigSource config) : Scene(info)
    {
        protected override IConfigSource GetConfig() => config;

        /// <summary>Install the <c>Scene.cs</c> 885 field on the rig's scene.</summary>
        public void SeedAsyncInventorySender() =>
            m_asyncInventorySender = new AsyncInventorySender(this);

        /// <summary>
        /// Install the <c>Scene.cs</c> 1702 field on the rig's scene, the way
        /// <c>SetModuleInterfaces</c> (1694-1708) does. Q912: a copy or a link the
        /// inventory service refuses reaches 1781's
        /// <c>m_dialogModule.SendAlertToUser</c>, and the field is null on a scene
        /// built through the one-argument constructor, so without this the alert is
        /// a <c>NullReferenceException</c> rather than a recording. The rig does not
        /// call <c>SetModuleInterfaces</c>, which would also assign the seven
        /// fields beside it, so this installs the one and leaves the rest.
        /// </summary>
        public void SeedDialogModule(IDialogModule module) => m_dialogModule = module;
    }

    /// <summary>What one offer produced, and the fakes it ran against.</summary>
    sealed class Rig
    {
        public List<string> Calls { get; } = [];
        public List<string> AgentAlerts { get; } = [];
        public List<string> Alerts { get; } = [];
        public List<InventoryItemBase> Added { get; } = [];
        public List<string> Deleted { get; } = [];
        public List<InventoryItemBase> BulkUpdates { get; } = [];
        public List<GridInstantMessage> RecipientMessages { get; } = [];
        public List<GridInstantMessage> Transferred { get; } = [];
        public List<string> Elements { get; } = [];
        public Scene Scene { get; set; }
        public EventQueueGetModule Events { get; set; }
        public Queue<byte[]> Queue { get; set; }
        public Delegate InstantMessage { get; set; }

        // Q941: the pin's own `LLClientView`, for the cases that walk 661's
        // fallback — the link's, the copy's and the create's, one apiece — and
        // null for every other case; see `WriterHarness`. The three viewer calls
        // below forward to it where it is set and record through the proxy where
        // it is not, so no recording this fixture already holds moves.
        public LLClientView Writer { get; set; }

        // Q626 folder give. The sender's tree the fixture serves, the
        // recipient's copies the give stores, and the walk's packets. The
        // recording lists are the copies in the order the give created them,
        // which is the storage order the walk reads them back in.
        public IInventoryService Inventory { get; set; }
        public Dictionary<UUID, InventoryFolderBase> SenderFolders { get; } = [];
        public Dictionary<UUID, FolderStore> SenderContent { get; } = [];
        public Dictionary<UUID, FolderStore> RecipientContent { get; } = [];
        public List<InventoryFolderBase> Folders { get; } = [];
        public List<InventoryItemBase> FolderItems { get; } = [];
        public JsonArray BulkFolder { get; set; }
        public int FolderSeq;
        public int ItemSeq;

        // Q665 (P5.34) accept and decline. The moves the module's arms make
        // through the inventory service, the items the item branch hands to
        // `SendInventoryItemCreateUpdate`, and the folder the folder branch's
        // bulk walk was called with (its transaction, the folder's own id).
        public List<string> Moved { get; } = [];

        // Q855 (P5.102): the two ids a removal deletes, one entry per id and in
        // the packet's order, each naming the call it came from. Its own list and
        // not `Deleted`, whose `principal:id` shape the give cases' recordings
        // already carry and which says nothing about which of the two deletes an
        // id came from.
        public List<string> Removed { get; } = [];
        public List<InventoryItemBase> CreateUpdates { get; } = [];
        public List<uint> CallbackIds { get; } = [];
        public UUID? BulkTransaction;

        // Q666: what the rig's `IMessageTransferModule` fake answers the
        // off-region branch's callback with (265-269).
        public bool TransferFails;

        // Q912 (P5.118): whether a bulk update is handed to the event queue as
        // well as recorded. The give's rows answer true and their elements are
        // what `Crc()` counts, so a row that answers false leaves that block
        // untouched. Q912's update rows carry masks of their own choosing and
        // `ObserveElementCrc` (2207-2233) recomputes the element's CRC over
        // `BulkFullMask` for all five of them, so an element built from one would
        // land in `crc.mismatched` and stale what that block witnesses. The
        // element writer itself is pinned by the give's rows and by Q213's take
        // oracle, and what Q912 records is which item the reply carried and
        // whether there was one.
        public bool RecordElements = true;

        // Q912: whether a block's write threw, which ends the pin's handler loop at
        // 10485 and leaves the blocks behind it unread.
        public bool Threw;

        // Q948 (P5.117): the assets the create block's landmark road stored, described
        // after the connector's own rewrite of the asset's id, and the folder rows the
        // four folder handlers handed to a write, in the order they were written. Its
        // own list and not `Folders`, whose `InventoryFolderBase` entries the folder
        // give's walk records and which says nothing about which handler wrote a row.
        // The counter `CreateCase.AddRefusals` closes over is a local of
        // `ObserveCreate` and not a field here, because it belongs to one case and not
        // to the rig.
        public List<object> StoredAssets { get; } = [];
        public List<InventoryFolderBase> FolderWrites { get; } = [];

        /// <summary>
        /// Q948 review FIX 4: the asset id each store left on the asset, in store
        /// order — <c>asset.FullID</c> read after <see cref="CreateStore"/> applies the
        /// connector's rewrite at 366-373, which is the value
        /// <c>InventoryAccessModule.cs</c> 218 hands the item.
        ///
        /// <see cref="StoredAssets"/> describes one asset as text and carries the drawn
        /// id as the <c>«drawn»</c> token, so it witnesses what the store did to the
        /// asset and says nothing about whether the item's own asset id is the id the
        /// store saw. This is the comparison's other side. A case that stores nothing
        /// leaves it empty, and its rows carry a null where the comparison would be.
        ///
        /// <c>DescribeCreate</c> reads the last entry rather than one per item because
        /// <c>ObserveCreate</c> builds a rig per case and a case makes at most one
        /// item and at most one store; the Rust replay reads the recorded
        /// <c>storedAssets</c> list beside the mock's own answer, so a case that broke
        /// the pairing would fail there rather than here.
        /// </summary>
        public List<UUID> StoredObserved { get; } = [];

        /// <summary>
        /// Q948: the lock the purge's two lists go in under. The purge handler
        /// (703-718) hands its work to <c>Util.FireAndForget</c>, so
        /// <see cref="FolderWrite"/> runs on a pool thread the case's own thread has
        /// already left, and a wait that saw the call term could otherwise serialise
        /// <c>folders</c> before the row it carried was added — one run recording an
        /// empty list for the three purge cases and the next recording a full one.
        /// The row goes in first and the call term second, under this lock, so a wait
        /// that sees the term sees the row with it.
        /// </summary>
        public readonly object WriteGate = new();
    }

    /// <summary>One folder's items and subfolders, in storage order.</summary>
    sealed class FolderStore
    {
        public List<InventoryItemBase> Items { get; } = [];
        public List<InventoryFolderBase> Folders { get; } = [];
    }

    static object Observe(Case c)
    {
        var config = new IniConfigSource();
        var info = new RegionInfo { RegionName = "Fixture" };
        info.RegionSettings.RegionUUID = RegionId;
        info.EstateSettings.ParentEstateID = EstateId;
        var scene = new FixtureScene(info, config);
        scene.Permissions.OnPropagatePermissions += () => c.Propagate;
        scene.Permissions.OnBypassPermissions += () => c.Bypass;

        var rig = new Rig { Scene = scene, TransferFails = c.TransferFails };
        var items = new Dictionary<UUID, InventoryItemBase>();
        if (!c.MissingItem)
        {
            var item = new InventoryItemBase(SourceItem, c.OwnedByOther ? Other : Sender)
            {
                AssetID = SourceAsset,
                AssetType = c.ItemType,
                InvType = c.ItemInvType,
                Folder = ObjectFolder,
                Name = c.ItemName,
                Description = c.ItemDescription,
                CurrentPermissions = c.ItemCurrent,
                BasePermissions = c.ItemBase,
                NextPermissions = c.ItemNext,
                EveryOnePermissions = c.ItemEveryone,
                GroupPermissions = c.ItemGroup,
                Flags = c.ItemFlags,
                SaleType = c.SaleType,
                SalePrice = c.SalePrice,
                CreatorId = Creator.ToString(),
                CreationDate = FixedDate,
                GroupID = UUID.Zero,
                GroupOwned = false,
            };
            items[item.ID] = item;
        }

        // Q626: the sender's folder tree the give reads. The top folder holds
        // two items and, when the case asks for one, a child folder that holds
        // a third. The child's type is a refused system type when the case says
        // so, which the recursion (1481-1485) skips.
        if (c.GiveFolder)
        {
            var top = new InventoryFolderBase(
                GivenFolder, c.FolderName, Sender, (short)c.FolderType, ObjectFolder,
                (ushort)c.FolderVersion);
            rig.SenderFolders[GivenFolder] = top;
            var topContent = new FolderStore();
            var itemA = FolderItem(FolderItemA, GivenFolder, "Given Folder Item A", c.TopItemNoTransfer);
            var itemB = FolderItem(FolderItemB, GivenFolder, "Given Folder Item B", false);
            topContent.Items.Add(itemA);
            topContent.Items.Add(itemB);
            items[itemA.ID] = itemA;
            items[itemB.ID] = itemB;
            if (c.FolderChild)
            {
                var child = new InventoryFolderBase(
                    GivenFolderChild, "Child Folder", Sender,
                    c.ChildDeniedType ? (short)FolderType.Trash : (short)FolderType.Object,
                    GivenFolder, 1);
                rig.SenderFolders[GivenFolderChild] = child;
                var childContent = new FolderStore();
                var itemC = FolderItem(FolderItemC, GivenFolderChild, "Given Folder Item C", false);
                childContent.Items.Add(itemC);
                items[itemC.ID] = itemC;
                topContent.Folders.Add(child);
                rig.SenderContent[GivenFolderChild] = childContent;
            }
            rig.SenderContent[GivenFolder] = topContent;
        }

        // The pin's GetItem looks an item up by inventory id alone
        // (XInventoryService.cs 755-763), so the owner mismatch of
        // Scene.Inventory.cs 1232 is reachable through it.
        var inventoryService = InputProxy.For<IInventoryService>((m, a) => m switch
        {
            "GetItem" => GetItem(rig, items, (UUID)a[1]),
            "AddItem" => AddItem(rig, items, c, (InventoryItemBase)a[0]),
            "DeleteItems" => DeleteItems(rig, (UUID)a[0], (List<UUID>)a[1]),
            "GetFolderForType" => FolderForType(rig, c, (UUID)a[0], (FolderType)a[1]),
            "GetRootFolder" => RootFolderCall(rig, c, (UUID)a[0]),
            "GetFolder" => GetFolderCall(rig, c, (UUID)a[0], (UUID)a[1]),
            "GetFolderContent" => FolderContentCall(rig, c, (UUID)a[0], (UUID)a[1]),
            "AddFolder" => AddFolderCall(rig, c, (InventoryFolderBase)a[0]),
            _ => Unexpected(rig, m),
        });
        rig.Inventory = inventoryService;
        scene.RegisterModuleInterface<IInventoryService>(inventoryService);
        scene.RegisterModuleInterface<IUserAccountService>(InputProxy.For<IUserAccountService>((m, a) => m switch
        {
            "GetUserAccount" => null,
            _ => Unexpected(rig, m),
        }));
        scene.RegisterModuleInterface<IMessageTransferModule>(InputProxy.For<IMessageTransferModule>((m, a) => m switch
        {
            "SendInstantMessage" => Transfer(rig, (GridInstantMessage)a[0], (MessageResultNotification)a[1]),
            _ => Unexpected(rig, m),
        }));
        rig.Events = new EventQueueGetModule();
        rig.Queue = NewQueue(rig);

        UUID recipientId = c.SelfRecipient ? Sender : Recipient;
        var sender = Client(rig, Sender, "Fixture Sender", "Fixture");
        IClientAPI recipientClient = sender;
        if (c.Present)
        {
            recipientClient = c.SelfRecipient ? sender : Client(rig, recipientId, "Fixture Recipient", "Fixture");
            AddPresence(scene, recipientClient);
        }

        var module = new InventoryTransferModule();
        module.Initialise(config);
        module.AddRegion(scene);
        module.RegionLoaded(scene);

        // AddRegion subscribed OnNewClient, and OnNewClient subscribes the
        // module to the client's instant-message event (125-129).
        Invoke(module, "OnNewClient", sender);
        if (rig.InstantMessage is null)
            throw new InvalidOperationException("the module did not subscribe OnInstantMessage");

        var im = new GridInstantMessage(
            scene, Sender, "Fixture Sender", recipientId,
            (byte)InstantMessageDialog.InventoryOffered, false, "here you go", UUID.Zero,
            false, Position, Bucket(c), true);
        rig.InstantMessage.DynamicInvoke(sender, im);

        return new
        {
            calls = rig.Calls.ToArray(),
            agentAlerts = rig.AgentAlerts.ToArray(),
            alerts = rig.Alerts.ToArray(),
            added = rig.Added.Select(i => DescribeItem(rig, i)).ToArray(),
            deleted = rig.Deleted.ToArray(),
            bulkUpdates = rig.BulkUpdates.Select(i => DescribeItem(rig, i)).ToArray(),
            recipientMessages = rig.RecipientMessages.Select(m => DescribeMessage(rig, m)).ToArray(),
            transferred = rig.Transferred.Select(m => DescribeMessage(rig, m)).ToArray(),
            elements = rig.Elements.ToArray(),
            // Q626 folder give: the copies the scene stored, the walk's packets
            // over them, and the tree the Rust replay rebuilds to reproduce the
            // walk. Empty for the item path, which records none of these.
            folders = rig.Folders.Select(f => DescribeFolder(f)).ToArray(),
            folderItems = rig.FolderItems.Select(i => DescribeFolderItem(i)).ToArray(),
            bulkFolder = rig.BulkFolder,
        };
    }

    /// <summary>
    /// Q854 (P5.101): what <c>Scene.MoveInventoryItem</c>
    /// (<c>Source/OpenSim.Region.Framework/Scenes/Scene.Inventory.cs</c>
    /// 1685-1700) does with the list <c>HandleMoveInventoryItem</c> raised, over
    /// a fake inventory service and a fake viewer — the one <c>MoveItems</c>
    /// call for the whole list, one <c>GetItem</c> read-back per block in packet
    /// order, and one <c>SendBulkUpdateInventory</c> element for every row that
    /// came back.
    ///
    /// The recording starts where the pin's packet handler ends.
    /// <c>LLClientView.HandleMoveInventoryItem</c>
    /// (<c>Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs</c>
    /// 10525-10545) has already built one <c>InventoryItemBase</c> per
    /// <c>InventoryData</c> block with <c>c.m_agentId</c> as its owner, the
    /// block's <c>FolderID</c> and <c>Util.FieldToString(datablock.NewName)</c>,
    /// and raised <c>OnMoveInventoryItem</c> once for the whole list; the decode
    /// from the wire to that list is Ferroan's circuit's and is proved by
    /// <c>an_inventory_move_packet_posts_the_scene_call</c>, not here. What
    /// follows is the scene's half, which is the half Ferroan's region ports.
    ///
    /// The scene and the event queue are the pinned ones; the inventory service
    /// and the mover's viewer are recording fakes, and an unstubbed method fails
    /// the run. The store is pre-seeded with each block already in the folder
    /// the packet asked for, because at the pin the service — not the scene —
    /// writes it, behind the connector.
    /// </summary>
    static object ObserveMove(MoveCase c)
    {
        var config = new IniConfigSource();
        var info = new RegionInfo { RegionName = "Fixture" };
        info.RegionSettings.RegionUUID = RegionId;
        info.EstateSettings.ParentEstateID = EstateId;
        var scene = new FixtureScene(info, config);

        var rig = new Rig { Scene = scene };

        var items = new Dictionary<UUID, InventoryItemBase>();
        foreach (var block in c.Items)
        {
            if (c.Missing.Contains(block.Id)) continue;
            var id = UUID.Parse(block.Id);
            items[id] = new InventoryItemBase(id, Sender)
            {
                AssetID = MoveAsset,
                AssetType = (int)AssetType.Object,
                InvType = (int)InventoryType.Object,
                Folder = UUID.Parse(block.Folder),
                Name = block.Name,
                Description = "a description",
                CurrentPermissions = FullPerm,
                BasePermissions = FullPerm,
                NextPermissions = (uint)(Mask.Move | Mask.Transfer),
                EveryOnePermissions = 0,
                GroupPermissions = 0,
                Flags = 0,
                SaleType = 0,
                SalePrice = 0,
                CreatorId = Creator.ToString(),
                CreationDate = FixedDate,
                GroupID = UUID.Zero,
                GroupOwned = false,
            };
        }

        var inventoryService = InputProxy.For<IInventoryService>((m, a) => m switch
        {
            "MoveItems" => MoveItemsCall(rig, (UUID)a[0], (List<InventoryItemBase>)a[1], c.MoveRefused),
            "GetItem" => GetItem(rig, items, (UUID)a[1]),
            _ => Unexpected(rig, m),
        });
        rig.Inventory = inventoryService;
        scene.RegisterModuleInterface<IInventoryService>(inventoryService);
        rig.Events = new EventQueueGetModule();
        rig.Queue = NewQueue(rig);

        // The mover. `Scene.MoveInventoryItem` reads `remoteClient.AgentId`
        // (1686) and sends the read-backs to that same client, so the agent the
        // recording carries is the circuit's and not one the packet named: the
        // packet's own `AgentData.AgentID` is never read past
        // `NeedValidateIDs`, which dropped a mismatched packet before the
        // handler ran.
        var mover = Client(rig, Sender, "Fixture Mover", "Fixture");

        // The list `HandleMoveInventoryItem` raises (10532-10543): one
        // `InventoryItemBase` per block, and nothing else on it — no asset id, no
        // masks, no creation date. That is why the read-back and not this list is
        // what the element carries, and why the pin's `MoveItems` gets a row it
        // cannot rename from.
        var raised = new List<InventoryItemBase>();
        foreach (var block in c.Items)
        {
            raised.Add(new InventoryItemBase(UUID.Parse(block.Id), Sender)
            {
                Folder = UUID.Parse(block.Folder),
                Name = block.Name,
            });
        }

        scene.MoveInventoryItem(mover, raised);

        return new
        {
            calls = rig.Calls.ToArray(),
            moved = rig.Moved.ToArray(),
            bulkUpdates = rig.BulkUpdates.Select(i => DescribeFolderItem(i)).ToArray(),
            elements = rig.Elements.ToArray(),
        };
    }

    /// <summary>
    /// `InventoryService.MoveItems(agentId, items)` (1691): one call for the
    /// whole list, and the recording keeps the two facts apart — one
    /// <c>moveItems</c> entry in <c>calls</c> for the call itself and one
    /// <c>moveItems:&lt;principal&gt;:&lt;id&gt;:&lt;folder&gt;</c> entry in
    /// <c>moved</c> per pair — so a reader can tell one call for N pairs from a
    /// call per pair. The principal is `remoteClient.AgentId` (1686).
    ///
    /// The pin's connector
    /// (<c>Source/OpenSim.Services.Connectors/Inventory/XInventoryServicesConnector.cs</c>
    /// 487-514) reads only <c>item.ID</c> and <c>item.Folder</c> off each row and
    /// sends two parallel lists, so the name the handler built never reaches the
    /// service: a viewer that renames an item by moving it does not rename it
    /// here either. <c>moved</c> carries no name, which is what Ferroan's
    /// <c>MOVEITEMS</c> request carries.
    /// </summary>
    static bool MoveItemsCall(Rig rig, UUID principal, List<InventoryItemBase> items, bool refused)
    {
        rig.Calls.Add("moveItems");
        foreach (var item in items)
        {
            rig.Moved.Add($"moveItems:{principal}:{item.ID}:{item.Folder}");
        }
        return !refused;
    }

    /// <summary>
    /// Q855 (P5.102): what <c>Scene.RemoveInventoryItem</c> (1855-1863) and
    /// <c>Scene.RemoveInventoryFolder</c> (1871-1875) do with the lists
    /// <c>HandleRemoveInventoryItem</c>, <c>HandleRemoveInventoryFolder</c> and
    /// <c>HandleRemoveInventoryObjects</c> raised, over a fake inventory service:
    /// one <c>DeleteFolders</c> for the whole folder list and one
    /// <c>DeleteItems</c> for the whole item list, each with
    /// <c>remoteClient.AgentId</c> as its principal, and nothing sent to the
    /// viewer.
    ///
    /// The two methods are <c>private</c>, so this reaches them by name over the
    /// pinned <c>Scene</c> — the same <see cref="MethodInfo"/> the pin's own
    /// <c>SubscribeToClientInventoryEvents</c> (3670-3690) binds to
    /// <c>OnRemoveInventoryFolder</c> and <c>OnRemoveInventoryItem</c>, and
    /// <see cref="RemoveSceneMethod"/> fails the run if a pin move renames or
    /// drops either rather than recording nothing.
    ///
    /// The fake stands in for the whole inventory service and not for its
    /// connector, so what this records is the scene's half and the ids the
    /// service is asked for. The connector behind it
    /// (<c>Source/OpenSim.Services.Connectors/Inventory/XInventoryServicesConnector.cs</c>
    /// 375-404, 516-534) sends every id in one list either way and checks none,
    /// and the service's own trash walk is what passes a nil folder id over
    /// (<c>Source/OpenSim.Services.InventoryService/XInventoryService.cs</c> 608-609),
    /// silently: the loop's one log line at 610 is commented out. Ferroan filters
    /// the nil ids out before the call and reports them under
    /// <c>inventory.remove-nil-folder</c>, so the recording carries the nil and
    /// the replay asserts that Ferroan does not — the divergence
    /// <c>docs/found/Q855.md</c> records.
    ///
    /// The scene is the pinned one; the inventory service and the remover's
    /// viewer are recording fakes, and an unstubbed method fails the run.
    /// </summary>
    static object ObserveRemove(RemoveCase c)
    {
        var config = new IniConfigSource();
        var info = new RegionInfo { RegionName = "Fixture" };
        info.RegionSettings.RegionUUID = RegionId;
        info.EstateSettings.ParentEstateID = EstateId;
        var scene = new FixtureScene(info, config);

        var rig = new Rig { Scene = scene };

        var inventoryService = InputProxy.For<IInventoryService>((m, a) => m switch
        {
            "DeleteFolders" => DeleteFoldersCall(rig, (UUID)a[0], (List<UUID>)a[1]),
            "DeleteItems" => DeleteItemsCall(rig, (UUID)a[0], (List<UUID>)a[1]),
            _ => Unexpected(rig, m),
        });
        rig.Inventory = inventoryService;
        scene.RegisterModuleInterface<IInventoryService>(inventoryService);
        rig.Events = new EventQueueGetModule();
        rig.Queue = NewQueue(rig);

        // The remover. Both methods read `remoteClient.AgentId` (1862, 1874) and
        // send the viewer nothing, so the agent the recording carries is the
        // circuit's and not one the packet named: neither handler reads past
        // `NeedValidateIDs`, which dropped a mismatched packet before it ran.
        var remover = Client(rig, Sender, "Fixture Remover", "Fixture");

        // 10575-10590: the two events in the order the packet's handlers raise
        // them, folders first, with one list cleared between the two (10586).
        if (c.RaiseFolder)
        {
            RemoveSceneMethod(scene, "RemoveInventoryFolder", remover, c.Folders);
        }
        if (c.RaiseItem)
        {
            RemoveSceneMethod(scene, "RemoveInventoryItem", remover, c.Items);
        }

        return new
        {
            calls = rig.Calls.ToArray(),
            removed = rig.Removed.ToArray(),
        };
    }

    /// <summary>
    /// Invoke one of the two private removal methods on the pinned scene. The
    /// lookup is over <see cref="Scene"/> and not over <see cref="FixtureScene"/>
    /// because the methods are declared on the partial class in
    /// <c>Scene.Inventory.cs</c> (42) and not in the rig's subclass, and the
    /// throw is the point: a pin move that renames, removes or makes public
    /// either method stops the recording instead of silently recording an empty
    /// one that every Ferroan replay would then match.
    /// </summary>
    static void RemoveSceneMethod(Scene scene, string method, IClientAPI remover, string[] ids)
    {
        var found = typeof(Scene).GetMethod(
                method,
                BindingFlags.Instance | BindingFlags.NonPublic)
            ?? throw new InvalidOperationException(
                $"the pinned Scene declares no private {method}(IClientAPI, List<UUID>)");
        var list = new List<UUID>();
        foreach (var id in ids)
        {
            list.Add(UUID.Parse(id));
        }
        found.Invoke(scene, [remover, list]);
    }

    /// <summary>
    /// <c>InventoryService.DeleteFolders(principal, folders)</c> (1874): one call
    /// for the whole list, and the recording keeps the two facts apart — one
    /// <c>deleteFolders</c> entry in <c>calls</c> for the call itself and one
    /// <c>deleteFolders:&lt;principal&gt;:&lt;id&gt;</c> entry in <c>removed</c>
    /// per id — so a reader can tell one call for N ids from a call per id. The
    /// pin discards the answer, so this always returns true and a case cannot
    /// turn it into a refusal.
    /// </summary>
    static bool DeleteFoldersCall(Rig rig, UUID principal, List<UUID> folders)
    {
        rig.Calls.Add("deleteFolders");
        foreach (var folder in folders)
        {
            rig.Removed.Add($"deleteFolders:{principal}:{folder}");
        }
        return true;
    }

    /// <summary>
    /// <c>InventoryService.DeleteItems(principal, items)</c> (1862): the same
    /// shape and the same discarded answer. The pin's service also drops each id
    /// from its item cache behind the connector
    /// (<c>XInventoryService.cs</c> 724-753), which is the store's own work and
    /// not something this recording can see through a fake.
    /// </summary>
    static bool DeleteItemsCall(Rig rig, UUID principal, List<UUID> items)
    {
        rig.Calls.Add("deleteItems");
        foreach (var item in items)
        {
            rig.Removed.Add($"deleteItems:{principal}:{item}");
        }
        return true;
    }

    /// <summary>
    /// Q912 (P5.118): what <c>Scene.UpdateInventoryItem</c>
    /// (<c>Scene.Inventory.cs</c> 1016-1166) does with the arguments
    /// <c>LLClientView.HandleUpdateInventoryItem</c> (10479-10509) raises, over a
    /// fake inventory service and a fake viewer.
    ///
    /// The scene method is called once per block, in packet order, which is what
    /// the handler's loop does (10485-10508). This loop carries the `try` the
    /// handler does not: a write that throws ends it, as a throw escaping 1141
    /// would, and `threw` records that the blocks behind it were never raised.
    ///
    /// The fake's <c>GetItem</c> hands back the same instance the scene mutates,
    /// which no service behind a connector can do, and that is what makes `stored`
    /// a witness of the in-memory edits and not only of the write: a row whose
    /// block carried no next-owner mask shows its new name here with no
    /// `updateItem` call beside it, exactly as the pin's own row does.
    /// </summary>
    static object ObserveUpdate(UpdateCase c)
    {
        var config = new IniConfigSource();
        var info = new RegionInfo { RegionName = "Fixture" };
        info.RegionSettings.RegionUUID = RegionId;
        info.EstateSettings.ParentEstateID = EstateId;
        var scene = new FixtureScene(info, config);

        var rig = new Rig { Scene = scene, RecordElements = false };

        var items = new Dictionary<UUID, InventoryItemBase>();
        foreach (var row in c.Stored)
            items[UUID.Parse(row.ItemId)] = EditItem(row);

        var inventoryService = InputProxy.For<IInventoryService>((m, a) => m switch
        {
            "GetItem" => GetItem(rig, items, (UUID)a[1]),
            "UpdateItem" => UpdateItemCall(rig, (InventoryItemBase)a[0], c.WriteThrows),
            _ => Unexpected(rig, m),
        });
        rig.Inventory = inventoryService;
        scene.RegisterModuleInterface<IInventoryService>(inventoryService);
        rig.Events = new EventQueueGetModule();
        rig.Queue = NewQueue(rig);

        // The editor. The scene method reads `remoteClient.AgentId` (1027, 1030)
        // and sends the reply to that same client (1157), so the agent the
        // recording carries is the circuit's and not one the packet named: the
        // handler reads no agent id at all, and `NeedValidateIDs` dropped a
        // mismatched packet before it ran.
        var editor = Client(rig, Sender, "Fixture Editor", "Fixture");

        foreach (var block in c.Items)
        {
            // 10487-10503's fourteen assignments, in the handler's own order and
            // over the block's own fields. `new()` and not the two-argument
            // constructor, because that is what the handler writes and because
            // neither `ID` nor `Owner` is read below: the item to update travels
            // as the third argument (10506) and the owner belongs to the row.
            var itemUpd = new InventoryItemBase
            {
                Name = block.Name,
                Description = block.Description,
                GroupID = UUID.Parse(block.GroupId),
                GroupOwned = block.GroupOwned,
                GroupPermissions = block.GroupMask,
                NextPermissions = block.NextOwnerMask,
                EveryOnePermissions = block.EveryoneMask,
                CreationDate = block.CreationDate,
                Folder = UUID.Parse(block.FolderId),
                InvType = block.InvType,
                SalePrice = block.SalePrice,
                SaleType = block.SaleType,
                Flags = block.Flags,
            };
            try
            {
                scene.UpdateInventoryItem(
                    editor, UUID.Parse(block.TransactionId), UUID.Parse(block.ItemId), itemUpd);
            }
            catch (Exception)
            {
                rig.Threw = true;
                break;
            }
        }

        return new
        {
            calls = rig.Calls.ToArray(),
            threw = rig.Threw,
            stored = c.Stored
                .Select(row => DescribeStored(items[UUID.Parse(row.ItemId)]))
                .ToArray(),
            bulkUpdates = rig.BulkUpdates.Select(DescribeStored).ToArray(),
        };
    }

    /// <summary>
    /// Q912: what <c>Scene.CopyInventoryItem</c> (1592-1645) does with the blocks
    /// <c>LLClientView.HandleCopyInventoryItem</c> (10511-10523) raises, over a
    /// fake inventory service, a fake viewer and — when a case asks for one — a fake
    /// library service.
    ///
    /// Each block is one invocation of the public method, in packet order, which is
    /// what the handler's `foreach` does. A block the method refuses (1610, 1614,
    /// or the missing `else` at 1644) sends nothing and the next one still runs.
    ///
    /// Q941: a case may also ask for the add's successful fallback —
    /// <see cref="CopyCase.RefuseFirstAdd"/> — which registers the pin's own
    /// writer as `ObserveLink` does, installs the presence 676 re-resolves and
    /// records the elements 681 and 682 enqueue as <c>placementBodies</c>.
    /// </summary>
    static object ObserveCopy(CopyCase c)
    {
        if (c.RefuseAdd && c.RefuseFirstAdd)
            throw new InvalidOperationException(
                "a copy case cannot ask for every add to be refused and for only the first to be refused at once");

        var config = new IniConfigSource();
        var info = new RegionInfo { RegionName = "Fixture" };
        info.RegionSettings.RegionUUID = RegionId;
        info.EstateSettings.ParentEstateID = EstateId;
        var scene = new FixtureScene(info, config);

        var rig = new Rig { Scene = scene, RecordElements = false };

        var items = new Dictionary<UUID, InventoryItemBase>();
        foreach (var row in c.Stored)
            items[UUID.Parse(row.ItemId)] = EditItem(row);

        if (c.LibraryOwner is not null || c.Library is not null)
        {
            if (c.LibraryOwner is null || c.Library is null)
            {
                throw new InvalidOperationException(
                    "a copy case names a library owner without a library row, or a row without an owner");
            }
            scene.RegisterModuleInterface<ILibraryService>(
                EditLibrary(rig, UUID.Parse(c.LibraryOwner), c.Library));
        }

        // Q941: the counter `CopyCase.RefuseFirstAdd` closes over, as in
        // `ObserveLink`. 616's add and 652's are the two calls one item makes, so
        // refusing the first and answering the second is what puts the item in the
        // fallback folder with 658's `originalFolder.IsNotZero()` still true. The
        // counter is local to this case, so no other copy case can see it, and the
        // short circuit keeps it at zero where the flag is false.
        var adds = 0;
        var inventoryService = InputProxy.For<IInventoryService>((m, a) => m switch
        {
            "GetItem" => GetItem(rig, items, (UUID)a[1]),
            "AddItem" => EditAddItem(rig, items, (InventoryItemBase)a[0], c.RefuseAdd || (c.RefuseFirstAdd && adds++ == 0)),
            "GetFolderForType" => EditFolderForType(rig, (UUID)a[0], (FolderType)a[1]),
            "GetRootFolder" => EditRootFolder(rig, (UUID)a[0]),
            // 680's read, reached only when the fallback's second add succeeded in
            // a folder other than the packet's — which is what `RefuseFirstAdd`
            // asks for and which no case that refuses every add reaches, 652's
            // false answer returning before 657.
            "GetFolder" => EditGetFolder(rig, (UUID)a[0]),
            _ => Unexpected(rig, m),
        });
        rig.Inventory = inventoryService;
        scene.RegisterModuleInterface<IInventoryService>(inventoryService);
        // 1781's alert, reached when the add was refused.
        scene.SeedDialogModule(EditDialog(rig));
        rig.Events = new EventQueueGetModule();
        rig.Queue = NewQueue(rig);

        // Q941: the one copy case that walks 661's fallback registers the queue and
        // builds the pin's own writer, exactly as `ObserveLink` does for the link
        // case — 13563-13568 and 13620-13626 both return before writing when the
        // scene has no `IEventQueue`, and the account fake is the presence
        // constructor's own read (`ScenePresence.cs` 1208) that `AddPresence` below
        // triggers. The session is the same rig value and for the same reason: the
        // rig's viewer has no circuit to take one from, so 13574's `SessionID` is
        // `WriterSession` and the recording carries it literally.
        WriterHarness writer = null;
        if (c.RefuseFirstAdd)
        {
            scene.RegisterModuleInterface<IUserAccountService>(InputProxy.For<IUserAccountService>((m, a) => m switch
            {
                "GetUserAccount" => null,
                _ => Unexpected(rig, m),
            }));
            scene.RegisterModuleInterface<IEventQueue>(rig.Events);
            writer = new WriterHarness(scene, Sender, WriterSession);
            rig.Writer = writer.View;
        }

        var copier = Client(rig, Sender, "Fixture Copier", "Fixture");
        // 676's presence: `ChangePlacement` re-resolves the item owner's and writes
        // on that presence's client, so the fallback case installs one. The other
        // copy cases never reach 676 and keep the rig as it was.
        if (c.RefuseFirstAdd) AddPresence(scene, copier);

        // Q941: the depth the queue stands at before the blocks run, so what is
        // counted and drained below is what the pin's writers put there. Nothing
        // enqueues during setup, so this is zero.
        var queued = rig.Queue.Count;

        foreach (var block in c.Items)
        {
            scene.CopyInventoryItem(
                copier, block.CallbackId, UUID.Parse(block.OldAgentId), UUID.Parse(block.OldItemId),
                UUID.Parse(block.NewFolderId), block.NewName);
        }

        // Q941: the elements the pin's own writers enqueued, in the order they
        // enqueued them — 681's removal first and 682's bulk update after, the
        // order `ChangePlacement`'s 681-682 gives. `Placehold` replaces the item's
        // own random id, the transaction 13632 draws, the CRC 13685 computes over
        // them and the date the core stamps at 1629, so two runs record the same
        // text; what is left is the pin's field order and the case's own values.
        // The bytes do not go through `ObserveElementCrc` for the reason
        // `BulkUpdateArrays` gives: 13685-13692's CRC masks with
        // `PermissionMask.All` where that check recomputes over `BulkFullMask`, and
        // a mismatch that is not one would stale what the `crc` block witnesses.
        // They are not unobserved either: the writer boundary's own
        // `ObservePlacementCrc` has already checked the element 13699 enqueued
        // against that mask and counted it into `crc.placementElement`, so the
        // CRC this drain strips to `«crc»` is a pinned value and not a blank.
        var enqueued = rig.Queue.Count - queued;
        var placementBodies = new List<string>();
        while (rig.Queue.Count > queued)
            placementBodies.Add(Placehold(rig, rig.Queue.Dequeue()));

        var result = new
        {
            calls = rig.Calls.ToArray(),
            agentAlerts = rig.AgentAlerts.ToArray(),
            createUpdates = rig.CreateUpdates.Select(DescribeNew).ToArray(),
            callbackIds = rig.CallbackIds.ToArray(),
            stored = c.Stored
                .Select(row => DescribeStored(items[UUID.Parse(row.ItemId)]))
                .ToArray(),
            // Q941: as in `ObserveLink` — how many elements the pin's writers
            // enqueued and their text. The eleven cases that never reach 661 carry
            // zero and the empty array.
            placementElements = enqueued,
            placementBodies = placementBodies.ToArray(),
        };
        writer?.Dispose();
        return result;
    }

    /// <summary>
    /// Q912: what the pin's private <c>Scene.HandleLinkInventoryItem</c>
    /// (1804-1848) does with the arguments
    /// <c>LLClientView.HandleLinkInventoryItem</c> (10429-10442) raises, over a fake
    /// inventory service, a fake viewer and a real presence.
    ///
    /// 426's `InventoryBlock` is a `Single` and not a variable list
    /// (`message_template.msg` 9133), so one packet is one invocation and this
    /// takes one case and not a loop.
    /// </summary>
    static object ObserveLink(LinkCase c)
    {
        var config = new IniConfigSource();
        var info = new RegionInfo { RegionName = "Fixture" };
        info.RegionSettings.RegionUUID = RegionId;
        info.EstateSettings.ParentEstateID = EstateId;
        var scene = new FixtureScene(info, config);

        var rig = new Rig { Scene = scene, RecordElements = false };

        var items = new Dictionary<UUID, InventoryItemBase>();
        // Q912: the counter `LinkCase.RefuseFirstAdd` closes over. 616's add and
        // 652's are the two calls one item makes, so refusing the first and
        // answering the second is what puts the item in the fallback folder with
        // 658's `originalFolder.IsNotZero()` still true. The counter is local to
        // this case, so no other link case can see it, and the short circuit keeps
        // it at zero where the flag is false.
        var adds = 0;
        var inventoryService = InputProxy.For<IInventoryService>((m, a) => m switch
        {
            "AddItem" => EditAddItem(rig, items, (InventoryItemBase)a[0], c.RefuseFirstAdd && adds++ == 0),
            "GetFolderForType" => EditFolderForType(rig, (UUID)a[0], (FolderType)a[1]),
            "GetRootFolder" => EditRootFolder(rig, (UUID)a[0]),
            // 680's read, reached only when 652's add succeeded in a folder other
            // than the one the packet named. The pin passes the *fallback* folder's
            // own owner and parent, which for the root `EditRootFolder` builds is
            // `Sender` and `UUID.Zero`.
            "GetFolder" => EditGetFolder(rig, (UUID)a[0]),
            _ => Unexpected(rig, m),
        });
        rig.Inventory = inventoryService;
        scene.RegisterModuleInterface<IInventoryService>(inventoryService);
        scene.SeedDialogModule(EditDialog(rig));
        // The presence constructor's own read, `ScenePresence.cs` 1208, which
        // throws a `NullReferenceException` on a scene with no user account
        // service. The two observers that install a presence already register
        // one (1563, 2967); this is the same fake answering null, so 1209's test
        // fails and 1217 builds the presence with no account and a
        // `GodController` whose `UserLevel` is 0 — which is the ordinary user
        // `LinkCase.ScriptCreatorsAreAdminsOnly` asks about, and not an absence of
        // a god controller.
        scene.RegisterModuleInterface<IUserAccountService>(InputProxy.For<IUserAccountService>((m, a) => m switch
        {
            "GetUserAccount" => null,
            _ => Unexpected(rig, m),
        }));
        rig.Events = new EventQueueGetModule();
        rig.Queue = NewQueue(rig);

        // Q941: the case that walks 661's fallback reaches the pin's own three
        // writers. 13563-13568 and 13620-13626 both read the scene for an
        // `IEventQueue` and return before writing when there is none, so the queue
        // the rig already built for the recipient is registered here and here only.
        WriterHarness writer = null;
        if (c.RefuseFirstAdd)
        {
            scene.RegisterModuleInterface<IEventQueue>(rig.Events);
            // The session 13574 writes beside the agent id is the viewer's own, and
            // the rig's viewer has no circuit to take one from, so the case names
            // one. It is a rig value with a rig's determinism: the element that
            // carries it is recorded as it stands below, and the replay builds its
            // seat over the same constant.
            writer = new WriterHarness(scene, Sender, WriterSession);
            rig.Writer = writer.View;
        }

        if (!c.AllowCreate && c.ScriptCreatorsAreAdminsOnly)
        {
            throw new InvalidOperationException(
                "a link case cannot ask for the rig's synthetic create-gate refusal and the shipped permissions module at once");
        }

        if (c.ScriptCreatorsAreAdminsOnly)
        {
            // 1812's gate answered by the pin's own module. `Initialise` reads the
            // two settings below out of the config and `AddRegion` subscribes
            // `CanCreateUserInventory` (315) on the same hub the synthetic handler
            // below subscribes, so the case witnesses 2478-2488 running and not a
            // handler this file wrote.
            //
            // `allowed_script_creators = Administrators` is the restriction 2483's
            // LSL clause tests at 2484; the default at 96 is `All`, which would
            // answer true.
            // `allow_grid_gods = true` is what makes the refusal rest on the
            // *linker*: 648 opens, 650 finds the present presence and 652 reads its
            // `GodController.UserLevel`, which `ScenePresence.cs` 1217 built at 0
            // because the account fake answers null. Left at its default of false,
            // 659 would answer false for everybody including an administrator, and
            // the case would witness a region that recognises no grid god rather
            // than one that restricts script creation to them.
            //
            // `serverside_object_permissions` is left alone: 158's default of true
            // makes `m_bypassPermissions` false, which is the state in which any of
            // these checks run at all.
            //
            // The config is the module's own and not the scene's, so the section it
            // adds cannot reach anything `FixtureScene` reads.
            var permissionsConfig = new IniConfigSource();
            var permissionsSection = permissionsConfig.AddConfig("Permissions");
            permissionsSection.Set("allowed_script_creators", "Administrators");
            permissionsSection.Set("allow_grid_gods", "true");
            var permissionsModule = new DefaultPermissionsModule();
            permissionsModule.Initialise(permissionsConfig);
            permissionsModule.AddRegion(scene);
        }

        if (!c.AllowCreate)
        {
            // 1812's gate. The hub walks subscribed handlers and answers true when
            // none is subscribed (`Scene.Permissions.cs` 1185-1197), so this is the
            // handler that turns the answer to false; `LinkCase.AllowCreate`'s doc
            // records what a real region subscribes here and why this case is not
            // that.
            scene.Permissions.OnCreateUserInventory += (int _, UUID _) => false;
        }

        var linker = Client(rig, Sender, "Fixture Linker", "Fixture");
        if (c.Present) AddPresence(scene, linker);

        // Q941: the depth the recipient's queue stands at before the link runs, so
        // what is counted below is what the pin's writers put there and not what an
        // earlier part of the case did. Nothing enqueues during setup, so this is
        // zero, and the subtraction is what makes the count a claim about the link.
        var queued = rig.Queue.Count;

        LinkSceneMethod(
            scene, linker, UUID.Parse(c.TransactionId), UUID.Parse(c.FolderId), c.CallbackId,
            c.Description, c.ItemName, c.InvType, c.Type, UUID.Parse(c.OldItemId));

        // Q941: the elements the pin's own writers enqueued, in the order they
        // enqueued them — 681's removal first and 682's bulk update after, the
        // order `ChangePlacement`'s 681-682 gives — through the same `Placehold`
        // the give's drain runs, so two runs record the same text. As in
        // `ObserveCopy`, these bytes stay out of `ObserveElementCrc`: 13685-13692's
        // CRC masks with `PermissionMask.All` where that check recomputes over
        // `BulkFullMask`, and a mismatch that is not one would stale what the
        // `crc` block witnesses. The writer boundary's `ObservePlacementCrc` has
        // checked them against that mask and counted them into
        // `crc.placementElement` before this drain runs.
        var enqueued = rig.Queue.Count - queued;
        var placementBodies = new List<string>();
        while (rig.Queue.Count > queued)
            placementBodies.Add(Placehold(rig, rig.Queue.Dequeue()));

        var result = new
        {
            calls = rig.Calls.ToArray(),
            agentAlerts = rig.AgentAlerts.ToArray(),
            createUpdates = rig.CreateUpdates.Select(DescribeNew).ToArray(),
            callbackIds = rig.CallbackIds.ToArray(),
            // Q941: how many elements the pin's own writers enqueued, and their
            // text. Two is 13586's and 13699's; one would mean a writer returned
            // early at 13563 or 13620, and zero would mean 661 never ran at all.
            // The six cases without a real writer carry zero, the empty array and
            // no `removeInventoryItems` or `bulkUpdateArrays` call to match them.
            placementElements = enqueued,
            placementBodies = placementBodies.ToArray(),
        };
        writer?.Dispose();
        return result;
    }

    /// <summary>
    /// Invoke the pin's private <c>HandleLinkInventoryItem</c> (1804-1848) with the
    /// nine arguments <c>LLClientView.HandleLinkInventoryItem</c> (10429-10442)
    /// raises the event with. The lookup is over <c>Scene</c> and not over
    /// <see cref="FixtureScene"/>, as <see cref="RemoveSceneMethod"/> records, and
    /// the throw is the point: a pin move that renames, removes or makes the method
    /// public stops the recording instead of recording an empty one that every
    /// Ferroan replay would then match.
    /// </summary>
    static void LinkSceneMethod(
        Scene scene, IClientAPI linker, UUID transactionId, UUID folderId, uint callbackId,
        string description, string name, sbyte invType, sbyte type, UUID oldItemId)
    {
        var found = typeof(Scene).GetMethod(
                "HandleLinkInventoryItem",
                BindingFlags.Instance | BindingFlags.NonPublic)
            ?? throw new InvalidOperationException(
                "the pinned Scene declares no private HandleLinkInventoryItem(IClientAPI, UUID, UUID, uint, string, string, sbyte, sbyte, UUID)");
        found.Invoke(scene, [linker, transactionId, folderId, callbackId, description, name, invType, type, oldItemId]);
    }

    /// <summary>
    /// <c>InventoryService.UpdateItem(item)</c> (1141): the pin discards the answer,
    /// so a refusal is a log line and nothing else, and this records the call and
    /// the row it was handed. The connector behind it
    /// (<c>Source/OpenSim.Services.Connectors/Inventory/XInventoryServicesConnector.cs</c>
    /// 448-485) catches nothing and sends <c>item.Owner</c> as the principal at 457,
    /// which is why the call carries it; a case whose write throws stands for an
    /// unreachable service, and the throw escapes 1141 and out of the handler's loop
    /// at 10485.
    /// </summary>
    static bool UpdateItemCall(Rig rig, InventoryItemBase item, bool throws)
    {
        rig.Calls.Add($"updateItem:{item.Owner}:{item.ID}");
        if (throws) throw new InvalidOperationException("the fixture's write failed");
        return true;
    }

    /// <summary>
    /// Q948 (P5.117): what the pinned
    /// <c>BasicInventoryAccessModule.CreateNewInventoryItem</c> (162-302) does with
    /// the eleven arguments <c>LLClientView.HandleCreateInventoryItem</c>
    /// (10411-10427) raises it with, over a fake inventory service, a fake asset
    /// service, a fake viewer and — when a case asks for one — a real presence.
    ///
    /// The module is the pin's own class, compiled into the oracle by
    /// <c>GiveOracle.csproj</c>, and it is built the way a region builds it:
    /// <c>Initialise</c> (76-90) reads the <c>[Modules] InventoryAccessModule</c>
    /// setting and <c>AddRegion</c> (107-118) stores the scene, registers the module
    /// interface and subscribes <c>EventManager.OnNewClient</c>. The handler is then
    /// invoked directly and not through that event, because <c>OnNewClient</c>
    /// (119-122) is the wiring Q911's row records and what this block records is the
    /// handler's own order, its masks and its replies.
    ///
    /// The eleventh argument is the one place the rig and the decoder differ in
    /// spelling and not in value: the delegate
    /// (<c>Source/OpenSim/Framework/IClientAPI.cs</c> 240-242) names it
    /// <c>everyoneMask</c> while the module's own parameter (165) is
    /// <c>nextOwnerMask</c>, and 10425 passes the packet's <c>NextOwnerMask</c>. The
    /// rig passes the case's <c>NextOwnerMask</c>, which is the packet's field.
    /// </summary>
    static object ObserveCreate(CreateCase c)
    {
        var config = new IniConfigSource();
        var info = new RegionInfo { RegionName = "Fixture" };
        info.RegionSettings.RegionUUID = RegionId;
        // 309's `presence.Scene.RegionInfo.RegionID`, which is the region's own id and
        // not the estate's: a real region sets both, and a landmark text that carried
        // a zero region id would not tell a replay which of the two 309 reads.
        info.RegionID = RegionId;
        info.EstateSettings.ParentEstateID = EstateId;
        var scene = new FixtureScene(info, config);

        var rig = new Rig { Scene = scene, RecordElements = false };

        // Q948 review FIX 2: the listener a case's add is posted to, built only for
        // a case that answers the add over the wire. Declared ahead of the service
        // fake below, which closes over it, and disposed at the end of the method —
        // after `addReplies` below has read the entries, since a `using` local is
        // disposed on leaving the block and not on leaving the `return`.
        using var responder = string.IsNullOrEmpty(c.AddReply)
            ? null
            : new AddResponder(AddReplySpecFor(c.AddReply));

        // The counter `CreateCase.AddRefusals` closes over, in the shape
        // `ObserveLink`'s `adds` has: `616` and `652` are the two adds one item can
        // make, so refusing the first and answering the second is what puts the item
        // in the fallback folder with `658`'s `originalFolder.IsNotZero()` still true.
        // `>` does not short circuit, so the counter advances on every add and a case
        // that refuses none leaves it at zero.
        var adds = 0;
        var inventoryService = InputProxy.For<IInventoryService>((m, a) => m switch
        {
            "AddItem" => CreateAddItem(rig, (InventoryItemBase)a[0], c, c.AddRefusals > adds++, responder),
            "GetFolder" => CreateGetFolder(rig, (UUID)a[0], (UUID)a[1], c),
            "GetFolderForType" => CreateFolderForType(rig, (UUID)a[0], (FolderType)a[1], c),
            "GetRootFolder" => CreateRootFolder(rig, (UUID)a[0], c),
            _ => Unexpected(rig, m),
        });
        scene.RegisterModuleInterface<IInventoryService>(inventoryService);
        scene.RegisterModuleInterface<IAssetService>(CreateAssets(rig, c));
        // 1781's alert, for the same reason and the same cost as the link block's.
        scene.SeedDialogModule(EditDialog(rig));
        // The presence constructor's own read, `ScenePresence.cs` 1208, which throws
        // a `NullReferenceException` on a scene with no user account service. The
        // link block's fake (2245) is the same one answering null, so 1209's test
        // fails and 1217 builds the presence with no account and a `GodController`
        // whose `UserLevel` is 0 — which is the ordinary user
        // `CreateCase.ScriptCreatorsAreAdminsOnly` asks about.
        scene.RegisterModuleInterface<IUserAccountService>(InputProxy.For<IUserAccountService>((m, a) => m switch
        {
            "GetUserAccount" => null,
            _ => Unexpected(rig, m),
        }));
        // 229's read, and the only road to it: the module asks the scene for an
        // `IEnvironmentModule` and returns at 230-231 when there is none, so a case
        // that wants the settings arm registers one and a case that wants the null arm
        // does not. The default asset is a value the case names and not a drawn one,
        // so 232's result reaches the item as a recorded number.
        if (c.EnvironmentModule)
        {
            scene.RegisterModuleInterface<IEnvironmentModule>(InputProxy.For<IEnvironmentModule>((m, a) => m switch
            {
                "GetDefaultAsset" => UUID.Parse(c.EnvironmentAssetId),
                _ => Unexpected(rig, m),
            }));
        }
        rig.Events = new EventQueueGetModule();
        rig.Queue = NewQueue(rig);

        if (!c.AllowCreate && c.ScriptCreatorsAreAdminsOnly)
        {
            throw new InvalidOperationException(
                "a create case cannot ask for the rig's synthetic create-gate refusal and the shipped permissions module at once");
        }

        if (c.ScriptCreatorsAreAdminsOnly)
        {
            // 170-171's gate answered by the pin's own module, configured exactly as
            // the link block's is and for the reason recorded there: `allowed_script_creators
            // = Administrators` is the restriction 2483's LSL clause tests, and
            // `allow_grid_gods = true` is what makes the refusal rest on the *creator*
            // rather than on a region that recognises no grid god at all.
            var permissionsConfig = new IniConfigSource();
            var permissionsSection = permissionsConfig.AddConfig("Permissions");
            permissionsSection.Set("allowed_script_creators", "Administrators");
            permissionsSection.Set("allow_grid_gods", "true");
            var permissionsModule = new DefaultPermissionsModule();
            permissionsModule.Initialise(permissionsConfig);
            permissionsModule.AddRegion(scene);
        }

        if (!c.AllowCreate)
        {
            // 170-171's gate with the rig's own handler, for the road a region with no
            // permissions module takes. The hub walks subscribed handlers and answers
            // true when none is subscribed (`Scene.Permissions.cs` 1185-1197).
            scene.Permissions.OnCreateUserInventory += (int _, UUID _) => false;
        }

        var creator = Client(rig, Sender, "Fixture Creator", "Fixture");
        if (c.Present) AddPresence(scene, creator);

        var moduleConfig = new IniConfigSource();
        var moduleSection = moduleConfig.AddConfig("Modules");
        moduleSection.Set("InventoryAccessModule", "BasicInventoryAccessModule");
        var module = new BasicInventoryAccessModule();
        module.Initialise(moduleConfig);
        module.AddRegion(scene);

        // 2910's argument, hoisted out of the call so that `DescribeCreate` compares
        // the item's own date against the one the module was given and not against
        // the case's input (Q948 review FIX 4). A case that named none has the
        // decoder's own `Util.UnixTimeSinceEpoch()` here, and 1769 stores the
        // argument unchanged, so the comparison is what says the item carries the
        // date the pin supplied rather than any other date a zeroed item would carry
        // the same text as.
        int supplied = c.CreationDate ?? Util.UnixTimeSinceEpoch();

        try
        {
            module.CreateNewInventoryItem(
                creator, UUID.Parse(c.TransactionId), UUID.Parse(c.FolderId), c.CallbackId,
                c.Description, c.ItemName, c.InvType, c.Type, c.SubType, c.NextOwnerMask,
                supplied);
        }
        catch (Exception)
        {
            // The connector catches nothing (`XInventoryServicesConnector.cs`
            // 448-485), so a write that throws escapes 616 and out of 1777's caller.
            rig.Threw = true;
        }

        return new
        {
            calls = rig.Calls.ToArray(),
            threw = rig.Threw,
            agentAlerts = rig.AgentAlerts.ToArray(),
            createUpdates = rig.CreateUpdates
                .Select(item => DescribeCreate(item, c, rig, supplied))
                .ToArray(),
            callbackIds = rig.CallbackIds.ToArray(),
            storedAssets = rig.StoredAssets.ToArray(),
            // Q948 review FIX 2: one entry per add, in the order the adds were
            // posted, empty for the twenty-four cases the rig's fake answers. Each
            // carries what the connector posted — the method and path of the
            // request line, the term names of the body in the order
            // `AddItem` (413-446) builds them and the body's length — and what the
            // service answered it with: the kind, the status and the literal bytes
            // the responder wrote, whether the connector threw, the exception's
            // type name when it did, and the bool `CheckReturn` (131-146) read out
            // of the answer. Nothing here is drawn or clocked, so every entry is
            // text a second run reproduces.
            addReplies = responder is null ? Array.Empty<object>() : responder.Records,
        };
    }

    /// <summary>
    /// Q948: <c>InventoryService.AddItem(item)</c>, reached from 1777 through
    /// <c>Scene.AddInventoryItem</c>'s 616 and 652. A refused add is recorded as the
    /// call and stored nowhere, for the reason <see cref="EditAddItem"/> records, and
    /// a throwing one stands for an unreachable service.
    ///
    /// Q948 review FIX 2 adds the fourth branch and not a fourth answer. A case with
    /// an <c>AddReply</c> hands the item to the pin's own
    /// <c>XInventoryServicesConnector</c> at <see cref="AddResponder.Uri"/>, so the
    /// false, the 503 and the malformed document all arrive as the connector's own
    /// outcomes at 836, 841 and 847 and not as this fake's. The wire branch wins
    /// over <paramref name="refuse"/>, which is why all three cases leave
    /// <c>AddRefusals</c> at zero: a case that asked for both would be answered by
    /// the listener and the counter would still advance, recording a refusal nothing
    /// made. The throw is recorded and rethrown with <c>throw;</c> so the original
    /// stack survives, because 847's rethrow is the fact the entry names and a
    /// wrapper would say the rig threw and not the connector.
    /// </summary>
    static bool CreateAddItem(
        Rig rig, InventoryItemBase item, CreateCase c, bool refuse, AddResponder responder)
    {
        rig.Calls.Add("addItem");
        if (c.AddThrows) throw new InvalidOperationException("the fixture's write failed");
        if (responder is not null)
        {
            // The string constructor (73-80) appends `/xinventory` to the URI,
            // registers no stat and leaves `m_requestTimeout` at -1. That is not an
            // infinite timeout: 838 builds the client through
            // `WebUtil.GetNewGlobalHttpClient`, whose `timeout > 0 ? timeout : 30000`
            // turns -1 into thirty seconds — which is what bounds the listener's
            // answer, and which disagrees with the connector's own field comment at
            // 62-63 naming 100 seconds. The code is the fact.
            bool added;
            try
            {
                added = new XInventoryServicesConnector(responder.Uri).AddItem(item);
            }
            catch (Exception e)
            {
                responder.Note(true, e.GetType().Name, false);
                throw;
            }
            responder.Note(false, null, added);
            return added;
        }
        if (refuse) return false;
        rig.Added.Add(item);
        return true;
    }

    /// <summary>
    /// Q948 review FIX 2: what a create's add answers, spelled as the three
    /// outcomes the review names. <c>Status</c> and <c>Body</c> are what
    /// <see cref="AddResponder"/> writes and <c>Kind</c> is the name the fixture
    /// carries, which is the case's own <c>AddReply</c> and not a derived one.
    ///
    /// <c>refused</c> is the reply <c>fixtures/give</c>'s sibling
    /// <c>fixtures/inventory-move-reply</c> calls <c>move-refused</c>: a 200 under a
    /// nonzero length carrying <c>RESULT False</c>, which 841 parses and
    /// <c>CheckReturn</c> (131-146) reads as false. Its bytes are
    /// <c>ServerUtils.BuildXmlResponse</c>'s (417-433) for a false <c>RESULT</c> —
    /// an <c>XmlDocument</c> with a declaration node, no formatting and one element
    /// per pair, whose <c>InnerXml</c> is therefore the document spelled out below
    /// and not a document of this file's invention. <c>unavailable</c> is a status
    /// 836's <c>EnsureSuccessStatusCode</c> throws on, and it carries no body
    /// because nothing reads one: the throw is at 836 and the length gate at 838 is
    /// behind it. <c>malformed</c> is the document <c>move-truncated</c> records —
    /// a 200 under a nonzero length that stops inside its own element — which the
    /// stream overload of <c>ParseXmlResponse</c> (537-545) throws on and 847
    /// rethrows. The string overload at 509-526 would have caught it and answered
    /// the empty map, which is <c>CheckReturn</c>'s false; that the add goes
    /// through the stream overload is the whole of what separates the third case
    /// from the first.
    /// </summary>
    record AddReplySpec(string Kind, int Status, string Body);

    static AddReplySpec AddReplySpecFor(string kind) => kind switch
    {
        "refused" => new(
            "refused", 200,
            "<?xml version=\"1.0\"?><ServerResponse><RESULT>False</RESULT></ServerResponse>"),
        "unavailable" => new("unavailable", 503, string.Empty),
        "malformed" => new("malformed", 200, "<ServerResponse><RESULT>"),
        _ => throw new InvalidOperationException(
            $"the fixture's add reply {kind} is not refused, unavailable or malformed"),
    };

    /// <summary>
    /// Q948 review FIX 2: the loopback listener a create's add is posted to, in
    /// place of the inventory service's other end, and the record of what each add
    /// posted and what it was answered with.
    ///
    /// The pin's <c>XInventoryServicesConnector</c> is the client on this side and
    /// nothing here imitates it: <see cref="CreateAddItem"/> hands the item to the
    /// pin's own <c>AddItem</c> (413-446), which builds the twenty-three-entry
    /// dictionary — <c>METHOD</c> and the twenty-two fields — posts it through
    /// <c>MakePostDicRequest</c> (791-864) and reads
    /// the answer back through 836's status check, 838's length gate and 841's
    /// stream parse. The listener writes the status and the bytes
    /// <see cref="AddReplySpec"/> names and nothing else, so the three outcomes the
    /// review asks for are the connector's and not a double's.
    ///
    /// One connection per add and <c>Connection: close</c> on every answer, because
    /// the connector asks for keep-alive at 817-819 and a 503 is thrown at 836
    /// before any body is read: a pooled connection would carry an unread body into
    /// the next request. <c>MoveReplyCases.Execute</c> in <c>tools/http-oracle</c>
    /// takes the same shape for the move's replies, and the header and body bounds
    /// below are the ones it sets, applied to the request the connector posts and
    /// not to a reply it reads.
    /// </summary>
    sealed class AddResponder : IDisposable
    {
        /// The bound on the request header block, read a byte at a time until the
        /// blank line that ends it, and refused when the block reaches it without
        /// one rather than parsed from the bytes that did arrive.
        const int HeaderBound = 16384;
        /// The bound on a body length the request declares.
        const int BodyBound = 262144;
        /// How long one connection may sit without sending its next byte.
        const int ReceiveMilliseconds = 20000;

        readonly TcpListener listener;
        readonly CancellationTokenSource stop = new();
        readonly Task loop;
        readonly List<Entry> entries = [];
        readonly object gate = new();

        /// The connection being served, so that <see cref="Dispose"/> can unblock
        /// the read waiting on it. Null between accepts.
        volatile TcpClient current;

        public AddResponder(AddReplySpec spec)
        {
            Spec = spec;
            listener = new TcpListener(IPAddress.Loopback, 0);
            listener.Start(1);
            Uri = "http://127.0.0.1:" + ((IPEndPoint)listener.LocalEndpoint).Port;
            loop = Task.Run(Serve);
        }

        public AddReplySpec Spec { get; }

        /// The URI the connector's own constructor (73-80) appends
        /// <c>/xinventory</c> to.
        public string Uri { get; }

        /// One add: what it posted, and what the service answered it with.
        sealed class Entry
        {
            public string Method;
            public string Path;
            public List<string> Terms = [];
            public int Bytes;
            public bool Threw;
            public string Exception;
            public bool Added;
        }

        /// One request as the listener read it, before its answer is known.
        sealed class Request
        {
            public string Method;
            public string Path;
            public List<string> Terms = [];
            public int Bytes;
        }

        /// The entries so far, in the order the adds were posted. Each carries the
        /// spec's three fields as well as the request and the outcome, so an entry
        /// is a whole account of one add and not a row that has to be read against
        /// a spec recorded somewhere else.
        public object[] Records
        {
            get
            {
                lock (gate)
                {
                    return entries
                        .Select(entry => (object)new
                        {
                            kind = Spec.Kind,
                            status = Spec.Status,
                            body = Spec.Body,
                            method = entry.Method,
                            path = entry.Path,
                            terms = entry.Terms.ToArray(),
                            bytes = entry.Bytes,
                            threw = entry.Threw,
                            exception = entry.Exception,
                            added = entry.Added,
                        })
                        .ToArray();
                }
            }
        }

        /// The outcome of the add the accept loop last answered, which is the one
        /// the connector has just returned from or thrown out of. The entry is
        /// appended before the answer is written and this runs after the connector
        /// has the answer, so the last entry is this add's and the two threads do
        /// not race over which entry it is.
        public void Note(bool threw, string exception, bool added)
        {
            lock (gate)
            {
                if (entries.Count == 0)
                {
                    throw new InvalidOperationException(
                        "the connector's add posted no request for the responder to answer");
                }
                Entry entry = entries[^1];
                entry.Threw = threw;
                entry.Exception = exception;
                entry.Added = added;
            }
        }

        void Serve()
        {
            while (!stop.IsCancellationRequested)
            {
                TcpClient client;
                try
                {
                    client = listener.AcceptTcpClient();
                }
                catch (Exception)
                {
                    // `Dispose` stopped the listener under a blocked accept.
                    return;
                }
                client.ReceiveTimeout = ReceiveMilliseconds;
                current = client;
                try
                {
                    using (client)
                    {
                        NetworkStream stream = client.GetStream();
                        Request request = ReadRequest(stream);
                        if (request is null)
                            continue;
                        lock (gate)
                        {
                            entries.Add(new Entry
                            {
                                Method = request.Method,
                                Path = request.Path,
                                Terms = request.Terms,
                                Bytes = request.Bytes,
                            });
                        }
                        Write(stream);
                    }
                }
                catch (Exception)
                {
                    // A connection that ended early, a `ReceiveTimeout` on one the
                    // client kept open, or a header block or a declared length
                    // outside its bound. The first two are the listener's own
                    // business. The last two end the loop with the entries already
                    // recorded standing, and a case whose add never reached an entry
                    // then carries one entry fewer than it has adds — which is the
                    // count the replay compares.
                    return;
                }
                finally
                {
                    current = null;
                }
            }
        }

        /// One request, or null when the client closed before sending one. The
        /// header is read a byte at a time because the blank line that ends it can
        /// fall anywhere inside a buffer, and the body is read to the length the
        /// request declares and no further.
        ///
        /// A head that reaches <see cref="HeaderBound"/> without that blank line is
        /// refused rather than decoded and parsed from the bytes that did arrive,
        /// and it throws for the reason the declared length below throws: `Serve`
        /// reads a null as a client that closed and accepts the next connection, and
        /// the client behind a bound is still connected with the rest of its head
        /// unread. Both therefore leave <see cref="Serve"/> through its catch.
        Request ReadRequest(NetworkStream stream)
        {
            var header = new List<byte>(256);
            var one = new byte[1];
            bool ended = false;
            while (header.Count < HeaderBound)
            {
                if (stream.Read(one, 0, 1) == 0)
                    return null;
                header.Add(one[0]);
                int n = header.Count;
                if (n >= 4 && header[n - 4] == '\r' && header[n - 3] == '\n'
                    && header[n - 2] == '\r' && header[n - 1] == '\n')
                {
                    ended = true;
                    break;
                }
            }
            if (!ended)
            {
                throw new InvalidOperationException(
                    $"the request head ran past {HeaderBound} bytes without a blank line");
            }
            string[] lines = Encoding.ASCII.GetString(header.ToArray())
                .Split("\r\n", StringSplitOptions.RemoveEmptyEntries);
            if (lines.Length == 0)
                return null;
            string[] requestLine = lines[0].Split(' ');
            if (requestLine.Length < 2)
                return null;

            int length = 0;
            foreach (string line in lines.Skip(1))
            {
                string[] pair = line.Split(':', 2);
                if (pair.Length != 2
                    || !pair[0].Trim().Equals("Content-Length", StringComparison.OrdinalIgnoreCase))
                {
                    continue;
                }
                string value = pair[1].Trim();
                if (!int.TryParse(value, out length) || length < 0 || length > BodyBound)
                {
                    throw new InvalidOperationException(
                        $"the posted add declares a body length of {value}, which is "
                        + $"outside 0..{BodyBound}");
                }
            }

            var body = new byte[length];
            int read = 0;
            while (read < length)
            {
                int got = stream.Read(body, read, length - read);
                if (got == 0)
                    break;
                read += got;
            }

            var request = new Request { Method = requestLine[0], Path = requestLine[1], Bytes = read };
            if (read > 0)
            {
                // Term names and not values. `ServerUtils.BuildQueryString` (355-411)
                // runs every key through `HttpUtility.UrlEncode`, and the twenty-three
                // keys `AddItem` (413-446) builds — `METHOD` and the twenty-two fields
                // — are alphanumerics, so an encoded
                // key is the key; the values are where the encoding lives, and the
                // recording carries them through the item's own row and not through
                // this. A term with no `=` at all is a value `BuildQueryString` left
                // empty at 405-409, and its name stands alone.
                string posted = Encoding.UTF8.GetString(body, 0, read);
                foreach (string term in posted.Split('&'))
                {
                    int equals = term.IndexOf('=');
                    request.Terms.Add(equals < 0 ? term : term[..equals]);
                }
            }
            return request;
        }

        /// The answer, written as one buffer so that a header block and a body
        /// cannot be split by Nagle against a delayed acknowledgement.
        void Write(NetworkStream stream)
        {
            byte[] body = Encoding.UTF8.GetBytes(Spec.Body);
            var head = new StringBuilder();
            head.Append("HTTP/1.1 ").Append(Spec.Status).Append(' ')
                .Append(Spec.Status == 503 ? "Service Unavailable" : "OK").Append("\r\n");
            head.Append("Content-Type: application/xml\r\n");
            head.Append("Content-Length: ").Append(body.Length).Append("\r\n");
            head.Append("Connection: close\r\n\r\n");
            byte[] prefix = Encoding.ASCII.GetBytes(head.ToString());
            byte[] whole = new byte[prefix.Length + body.Length];
            Buffer.BlockCopy(prefix, 0, whole, 0, prefix.Length);
            Buffer.BlockCopy(body, 0, whole, prefix.Length, body.Length);
            stream.Write(whole, 0, whole.Length);
            stream.Flush();
        }

        public void Dispose()
        {
            stop.Cancel();
            listener.Stop();
            // Closes the connection the accept loop is serving, which is what
            // unblocks the read waiting on it; without this the loop outlives the
            // case by the twenty seconds `ReceiveTimeout` allows.
            TcpClient client = current;
            client?.Close();
            try
            {
                loop.Wait(TimeSpan.FromSeconds(5));
            }
            catch (Exception)
            {
                // The loop ended on the cancel, so what it ended on is not of it.
            }
            stop.Dispose();
        }
    }

    /// <summary>
    /// Q948: the two reads 173 makes and the two 628-650 makes. The first is the
    /// packet's own folder and answers the row the case seats; a read of any other id
    /// is <c>Scene.ChangePlacement</c>'s 680 lookup of the fallback folder's parent,
    /// and it answers the folder <see cref="EditGetFolder"/> answers for the link
    /// block so the placement alert's text is the same text in both blocks.
    /// </summary>
    static InventoryFolderBase CreateGetFolder(Rig rig, UUID principal, UUID id, CreateCase c)
    {
        rig.Calls.Add($"getFolder:{id}");
        if (!id.Equals(UUID.Parse(c.FolderId)))
            return new InventoryFolderBase(EditParentFolder, EditParentFolderName, principal, UUID.Zero);
        if (c.FolderMissing) return null;
        return new InventoryFolderBase(id, c.FolderName, c.FolderOwnedByOther ? Other : principal, c.FolderType, UUID.Zero, 1);
    }

    /// <summary>
    /// Q948: 177's <c>GetFolderForType</c> and 629-636's, which the two share because
    /// both go through the inventory service and the call string carries the type
    /// either way. <c>NoFallbackFolder</c> answers null to both, which is the only
    /// road to 646-648's log and then to 1779-1785's alert.
    /// </summary>
    static InventoryFolderBase CreateFolderForType(Rig rig, UUID principal, FolderType type, CreateCase c)
    {
        rig.Calls.Add($"folderForType:{(int)type}");
        return c.NoFallbackFolder ? null : new InventoryFolderBase(ObjectFolder, "objects", principal, UUID.Zero);
    }

    static InventoryFolderBase CreateRootFolder(Rig rig, UUID principal, CreateCase c)
    {
        rig.Calls.Add("rootFolder");
        return c.NoFallbackFolder ? null : new InventoryFolderBase(RootFolder, "root", principal, UUID.Zero);
    }

    /// <summary>
    /// Q948: the rig's asset service. The create path reaches it twice — 215's store
    /// of a landmark's asset and <c>Scene.GetDefaultScriptAsset</c>'s
    /// (<c>Scene.Inventory.cs</c> 211-231) metadata read and, only when a loaded
    /// engine takes Lua, its store of the default script. No case registers a script
    /// engine, so 215's <c>AnyEngineAcceptsCompileTarget</c> is false and the
    /// metadata read is never reached; the stub is here so that a pin move which
    /// starts reaching it records a call instead of failing the run.
    /// </summary>
    static IAssetService CreateAssets(Rig rig, CreateCase c) => InputProxy.For<IAssetService>((m, a) => m switch
    {
        "Store" => CreateStore(rig, (AssetBase)a[0], c),
        "GetMetadata" => CreateGetMetadata(rig),
        _ => Unexpected(rig, m),
    });

    static AssetBase CreateGetMetadata(Rig rig)
    {
        rig.Calls.Add("assetGetMetadata");
        return null;
    }

    /// <summary>
    /// Q948: <c>AssetServicesConnector.Store</c> (314-374), which the landmark branch
    /// calls at 215 and whose answer it throws away. What reaches the item is therefore
    /// the asset's own state after the store ran, and the fake applies the
    /// connector's one mutation: an answer that is neither empty nor zero and that
    /// differs from the asset's string id replaces it at 366-373.
    ///
    /// That assignment moves <c>FullID</c> as well as the string id, because
    /// <c>AssetMetadata.ID</c>'s setter (<c>Source/OpenSim.Framework/AssetBase.cs</c>
    /// 321-330) parses the value and keeps <c>m_fullid</c> in step with it at 325 —
    /// and 218 reads <c>asset.FullID</c>. So an asset service that answers a landmark's store
    /// with another UUID hands the item the answer and not the id
    /// <c>Scene.CreateAsset</c> drew, and the <c>replace</c> case records that.
    /// </summary>
    static string CreateStore(Rig rig, AssetBase asset, CreateCase c)
    {
        rig.Calls.Add("assetStore");
        // Read before the answer is applied: `Scene.CreateAsset` (1650-1657) drew it
        // with `UUID.Random()` and the four-argument `AssetBase` constructor
        // (106-124) put it in `FullID`, so this is the id the item would have carried
        // had the store left the asset alone.
        UUID drawn = asset.FullID;
        string answer = c.StoreAnswer switch
        {
            "keep" => asset.ID,
            "replace" => CreateReplacedAssetId,
            "empty" => string.Empty,
            _ => throw new InvalidOperationException(
                $"the fixture's store answer {c.StoreAnswer} is not keep, replace or empty"),
        };
        if (!string.IsNullOrEmpty(answer) && answer != UUID.ZeroString && answer != asset.ID)
            asset.ID = answer;
        // Q948 review FIX 4: the id the item is handed. 218 reads `asset.FullID`
        // after the store ran, so this is read after the rewrite above and not out
        // of `drawn`, and `DescribeCreate` compares the item's own asset id with it.
        rig.StoredObserved.Add(asset.FullID);
        rig.StoredAssets.Add(DescribeAsset(asset, drawn));
        return answer;
    }

    /// <summary>
    /// One asset the rig's store was asked to keep, after the connector's own rewrite.
    /// <c>Scene.CreateAsset</c> (1650-1657) draws <c>UUID.Random()</c>, so the drawn id
    /// does not survive a second run as a value: the recording carries the fact that it
    /// was a fresh version 4, whether the store's answer moved the asset off it, and —
    /// when it did — the answer in place of the drawn one.
    /// </summary>
    static object DescribeAsset(AssetBase asset, UUID drawn)
    {
        bool kept = asset.FullID.Equals(drawn);
        return new
        {
            name = asset.Name,
            description = asset.Description,
            assetType = asset.Type,
            creatorId = asset.CreatorID,
            dataLength = asset.Data?.Length ?? 0,
            dataText = asset.Data is null ? null : Encoding.UTF8.GetString(asset.Data),
            fullIdGenerated = drawn.Guid.Version == 4,
            fullIdIsTheDrawnOne = kept,
            storedId = kept ? "«drawn»" : asset.ID,
        };
    }

    /// <summary>
    /// One item <c>Scene.CreateNewInventoryItem</c>'s private core (1745-1786) built,
    /// for a create case's reply. Every field below is read off the item the pin
    /// built and off no case fact alone, 1769's creation date included: a case that named
    /// its date records what the item now carries and so witnesses the pass-through
    /// rather than restating its own input, while a case that left it null records
    /// the fact that the decoder's own <c>Util.UnixTimeSinceEpoch()</c> (10426)
    /// reached it, because a raw run-time value does not survive a second run.
    /// Exactly one of the two is present in every row.
    ///
    /// Q948 review FIX 4 added the two comparisons that sit beside those two
    /// normalisations, because each of them normalises a value the item itself
    /// carries into a fact the case already stated. <see cref="CreateAssetIdValue"/>
    /// maps every id outside its membership list to null and <c>assetIdDrawn</c>
    /// then labels that null "drawn", so an unrelated random UUID substituted on a
    /// landmark item records the same text as the drawn one; and
    /// <c>creationDateIsNow</c> is read off the case's input alone, so a
    /// clock-dated item whose returned date was zeroed records the same text as one
    /// carrying the clock's. Both facts are now compared against what the run
    /// observed instead of against what the case asked for — the asset id at the
    /// store (<see cref="Rig.StoredObserved"/>) and the date 2910 supplied — and the
    /// stable result of each comparison is recorded beside the value it qualifies.
    /// <c>assetIdIsTheStoredOne</c> is null for a case that stores nothing and has no
    /// store's id to compare with; <c>creationDateIsTheSuppliedOne</c> is true in
    /// every row, 1769 storing its argument unchanged.
    /// </summary>
    static object DescribeCreate(InventoryItemBase item, CreateCase c, Rig rig, int supplied)
    {
        string assetId = CreateAssetIdValue(item.AssetID);
        UUID? stored = rig.StoredObserved.Count == 0 ? null : rig.StoredObserved[^1];
        return new
        {
            idGenerated = item.ID.Guid.Version == 4,
            assetId,
            assetIdDrawn = assetId is null,
            assetIdIsTheStoredOne =
                stored is null ? null : (bool?)item.AssetID.Equals(stored.Value),
            folder = item.Folder.ToString(),
            owner = item.Owner.ToString(),
            name = item.Name,
            description = item.Description,
            assetType = item.AssetType,
            invType = item.InvType,
            creatorId = item.CreatorId,
            creatorData = item.CreatorData,
            currentPermissions = item.CurrentPermissions,
            basePermissions = item.BasePermissions,
            nextPermissions = item.NextPermissions,
            everyOnePermissions = item.EveryOnePermissions,
            groupPermissions = item.GroupPermissions,
            flags = item.Flags,
            groupId = item.GroupID.ToString(),
            groupOwned = item.GroupOwned,
            saleType = (int)item.SaleType,
            salePrice = item.SalePrice,
            creationDate = c.CreationDate is null ? null : (int?)item.CreationDate,
            creationDateIsNow = c.CreationDate is null,
            creationDateIsTheSuppliedOne = item.CreationDate == supplied,
            experienceId = item.ExperienceID.ToString(),
        };
    }

    /// <summary>
    /// The asset ids a create case's item carries as a value and not as a drawn one:
    /// the zero every road but the landmark's passes (291), the three the module's own
    /// arms name (264's <c>Constants.EmptyNotecardID</c>, 274's
    /// <c>Constants.DefaultMaterialID</c> and <c>Scene.GetDefaultScriptAsset</c>'s
    /// <c>Constants.DefaultScriptID</c>), the environment module's answer (232) and the
    /// id an asset service's store answered a landmark with, which
    /// <c>AssetMetadata.ID</c>'s setter (321-330) carries into <c>FullID</c> and so
    /// into 218's argument. Two of the three constants are themselves version 4
    /// (<c>Source/OpenSim.Framework/Constants.cs</c> 73 and 78), and so is every id in
    /// this fixture's <c>D0</c>-<c>D6</c> run, so the test is membership and not the
    /// version nibble <see cref="DescribeNew"/> uses for an item's own id.
    /// </summary>
    static string CreateAssetIdValue(UUID id) =>
        id.IsZero()
        || id == Constants.EmptyNotecardID
        || id == Constants.DefaultMaterialID
        || id == Constants.DefaultScriptID
        || id.Equals(UUID.Parse(CreateEnvironmentAssetId))
        || id.Equals(UUID.Parse(CreateReplacedAssetId))
            ? id.ToString()
            : null;

    /// <summary>
    /// Q948: what the pinned scene's four folder handlers
    /// (<c>Source/OpenSim.Region.Framework/Scenes/Scene.PacketHandlers.cs</c>
    /// 639-735) do with the arguments <c>LLClientView</c>'s decoders (10372-10477)
    /// raise them with, over a fake inventory service and a fake viewer.
    ///
    /// The purge handler (703-718) hands its work to <c>Util.FireAndForget</c>, whose
    /// default is <c>QueueUserWorkItem</c> (<c>Source/OpenSim.Framework/Util.cs</c>
    /// 193-194), so <c>PurgeFolder</c> runs on a pool thread and the handler has
    /// already returned by the time the rig could read the calls. The rig waits for
    /// the call rather than recording an empty list, and the row's
    /// <c>purged</c> says whether it landed at all — a wait that timed out would
    /// record an empty list and pass a replay that never purges, which is the one
    /// failure this block cannot afford.
    /// </summary>
    static object ObserveFolder(FolderCase c)
    {
        var config = new IniConfigSource();
        var info = new RegionInfo { RegionName = "Fixture" };
        info.RegionSettings.RegionUUID = RegionId;
        info.EstateSettings.ParentEstateID = EstateId;
        var scene = new FixtureScene(info, config);

        var rig = new Rig { Scene = scene, RecordElements = false };

        // The rows the fake holds, so that a handler which mutates the row it read
        // (669-671, 686) hands the write the same object and the recording carries
        // the row as it stood after the mutation.
        var rows = new Dictionary<UUID, InventoryFolderBase>();
        var inventoryService = InputProxy.For<IInventoryService>((m, a) => m switch
        {
            "AddFolder" => FolderWrite(rig, "addFolder", (InventoryFolderBase)a[0], c),
            "GetFolder" => FolderGetFolder(rig, (UUID)a[0], (UUID)a[1], c, rows),
            "UpdateFolder" => FolderWrite(rig, "updateFolder", (InventoryFolderBase)a[0], c),
            "MoveFolder" => FolderWrite(rig, "moveFolder", (InventoryFolderBase)a[0], c),
            "PurgeFolder" => FolderWrite(rig, "purgeFolder", (InventoryFolderBase)a[0], c),
            _ => Unexpected(rig, m),
        });
        scene.RegisterModuleInterface<IInventoryService>(inventoryService);
        scene.SeedDialogModule(EditDialog(rig));
        rig.Events = new EventQueueGetModule();
        rig.Queue = NewQueue(rig);

        var owner = Client(rig, Sender, "Fixture Folder", "Fixture");
        var folderId = UUID.Parse(c.FolderId);
        var parentId = UUID.Parse(c.ParentId);
        try
        {
            switch (c.Op)
            {
                case "create":
                    scene.HandleCreateInventoryFolder(owner, folderId, c.Type, c.Label, parentId);
                    break;
                case "update":
                    scene.HandleUpdateInventoryFolder(owner, folderId, c.Type, c.Label, parentId);
                    break;
                case "move":
                    scene.HandleMoveInventoryFolder(owner, folderId, parentId);
                    break;
                case "purge":
                    scene.HandlePurgeInventoryDescendents(owner, folderId);
                    WaitFor(rig, "purgeFolder");
                    break;
                default:
                    throw new InvalidOperationException($"the fixture's folder operation {c.Op} is not create, update, move or purge");
            }
        }
        catch (Exception)
        {
            // 643's `AddFolder`, 672's `UpdateFolder` and 687's `MoveFolder` all sit
            // behind a connector that catches nothing
            // (`XInventoryServicesConnector.cs` 344-411), so a throw escapes the
            // handler. `PurgeFolderAsync` (720-735) catches, so a purge case that
            // throws is recorded by its own row and not by `threw`.
            rig.Threw = true;
        }

        return new
        {
            calls = rig.Calls.ToArray(),
            threw = rig.Threw,
            purged = rig.Calls.Contains("purgeFolder"),
            agentAlerts = rig.AgentAlerts.ToArray(),
            folders = rig.FolderWrites.Select(DescribeFolderWrite).ToArray(),
        };
    }

    /// <summary>
    /// Q948: 666's and 683's reads. A missing row answers null, which is what makes
    /// both handlers write nothing; an owned-by-another row is not a road either of
    /// the two takes, because neither reads the owner, and the case that asks for one
    /// records the row as it was read.
    /// </summary>
    static InventoryFolderBase FolderGetFolder(
        Rig rig, UUID principal, UUID id, FolderCase c, Dictionary<UUID, InventoryFolderBase> rows)
    {
        rig.Calls.Add($"getFolder:{id}");
        if (c.RowMissing) return null;
        if (!rows.TryGetValue(id, out var row))
        {
            row = new InventoryFolderBase(
                id, c.RowName, c.RowOwnedByOther ? Other : principal, c.RowType, UUID.Parse(c.RowParentId), 1);
            rows[id] = row;
        }
        return row;
    }

    /// <summary>
    /// Q948: the four writes the handlers make. The row is recorded as it was handed
    /// over, which for the update and the move is after 669-671's and 686's
    /// in-place mutation and for the create and the purge is the row the handler
    /// built (642, 722). A refusal answers false, which is all three handlers test,
    /// and a throw escapes them.
    /// </summary>
    static bool FolderWrite(Rig rig, string call, InventoryFolderBase folder, FolderCase c)
    {
        // The row first and the call term second, under one lock, for the reason
        // `Rig.WriteGate` records: `WaitFor` waits on the term and the fixture is
        // written from the row, so the two have to land together or in that order.
        lock (rig.WriteGate)
        {
            rig.FolderWrites.Add(folder);
            rig.Calls.Add(call);
        }
        if (c.WriteThrows) throw new InvalidOperationException("the fixture's write failed");
        return !c.WriteRefused;
    }

    /// <summary>
    /// Wait up to five seconds for a call the pin handed to <c>Util.FireAndForget</c>.
    /// The wait is bounded so that a hang fails the run instead of hanging it, and
    /// <c>purged</c> reports what happened rather than assuming it.
    /// </summary>
    static void WaitFor(Rig rig, string call)
    {
        for (int i = 0; i < 500; i++)
        {
            bool landed;
            lock (rig.WriteGate) landed = rig.Calls.Contains(call);
            if (landed) return;
            Thread.Sleep(10);
        }
    }

    /// <summary>
    /// One folder row a handler handed to a write, under the names the Rust replay
    /// use. This is not <see cref="DescribeFolder"/>, which is Q626's walk block and
    /// carries no owner: 641 builds a created row with the caller's agent id and 663
    /// and 696 read a stored row whose owner neither handler tests, so the owner is
    /// a field of this block's own and the two describers stay apart. <c>Type</c> is a
    /// short and <c>Version</c> a ushort at the pin and both are recorded as integers,
    /// as Q626's are.
    /// </summary>
    static object DescribeFolderWrite(InventoryFolderBase folder) => new
    {
        id = folder.ID.ToString(),
        name = folder.Name,
        owner = folder.Owner.ToString(),
        type = (int)folder.Type,
        parent = folder.ParentID.ToString(),
        version = (int)folder.Version,
    };

    // -----------------------------------------------------------------------
    // Q948 review FIX 1: the CreateInventoryCategory capability
    // -----------------------------------------------------------------------

    /// <summary>
    /// Q948 review FIX 1: the request document <see cref="CategoryBody"/> builds
    /// from the four terms 1231-1250 reads, spelled as
    /// <c>crates/ferroan-region/src/inventory_category_caps.rs</c>'s own
    /// <c>body_str</c> spells it so the two agree where they overlap. The name is
    /// not escaped, because no case in the block names a folder with an XML
    /// special in it and a case that did would carry its document in
    /// <see cref="CategoryCase.Body"/>.
    /// </summary>
    static string CategoryBody(string folder, string parent, string name, short type) =>
        $"<llsd><map><key>folder_id</key><uuid>{folder}</uuid><key>parent_id</key>"
        + $"<uuid>{parent}</uuid><key>name</key><string>{name}</string><key>type</key>"
        + $"<integer>{type}</integer></map></llsd>";

    /// <summary>
    /// Q948 review FIX 1: one <c>CreateInventoryCategory</c> request, the one HTTP
    /// door a viewer has for making an inventory folder
    /// (<c>Source/OpenSim.Region.ClientStack.LindenCaps/BunchOfCaps/BunchOfCaps.cs</c>
    /// 1190-1278).
    ///
    /// <paramref name="Body"/> is the request's own document and is posted verbatim;
    /// empty, <see cref="CategoryBody"/> builds one from the four terms. The four
    /// cases whose body is a shape the four terms cannot spell carry their own
    /// document.
    ///
    /// <paramref name="Present"/> and <paramref name="Deleted"/> are 1203's two
    /// halves and <paramref name="NoInventoryService"/> is 1197's. The rest are the
    /// service's answers, and <paramref name="ReadName"/> /
    /// <paramref name="ReadType"/> / <paramref name="ReadParentId"/> are what 1257's
    /// double check reads back — all three differing from the request's on purpose,
    /// so a reply built over the row 1252 constructed rather than over the row the
    /// service answered fails.
    ///
    /// There is no alert and no create update in this block, and the dialog module
    /// is therefore not seeded: 1190 takes an <c>IOSHttpRequest</c> and an
    /// <c>IOSHttpResponse</c> and no client, so the handler sends the viewer nothing
    /// on any road. That is the one thing this capability and the folder block
    /// share with the create block and not by accident — the create's reply is
    /// 1777's and the folder block's alert is 1781's.
    /// </summary>
    record CategoryCase(
        string Name,
        string Body = "",
        string Method = "POST",
        string Agent = CategoryAgent,
        string FolderId = CategoryFolderId,
        string ParentId = CategoryParentId,
        string Label = "A New Category",
        short Type = (short)FolderType.Object,
        bool Present = true,
        bool Deleted = false,
        bool NoInventoryService = false,
        bool RowMissing = false,
        bool WriteRefused = false,
        bool WriteThrows = false,
        bool ReadThrows = false,
        string ReadName = "the stored folder",
        short ReadType = (short)FolderType.Snapshot,
        string ReadParentId = CategoryReadParentId);

    static readonly CategoryCase[] Categories =
    [
        // 1252-1268: the plain road. The add is answered true, 1257's double check
        // reads a row back whose name, type and parent all differ from the ones the
        // body carried, and the reply is built over the row that was read.
        new("a-category-the-viewer-creates"),
        // 1252's `(short)folderType` over a zero. `FolderType` declares no member
        // spelled zero — its lowest is `Texture = 0` — so a viewer sending 0 sends a
        // defined type and 1253 is asked to store it without comment. The zero stops
        // there: 1257 reassigns `folder` to the read-back row, and the 1261-1269
        // reply carries the stored folder's type and not the request's.
        new("a-category-of-type-zero", Type: 0),
        // 1245-1246's cut. Eighty units, cut to 63 before the service is asked, so
        // the row 1253 hands over carries the cut and the reply carries what the
        // read answered. ASCII and not astral on purpose: 63 units of an astral
        // character split its pair, which the pin writes as U+FFFD through
        // `Util.UTF8NBGetbytes` and Ferroan's cut does not, and that divergence is
        // `docs/found/Q911.md`'s and the unit test in
        // `inventory_category_caps.rs`, not a case this fixture can settle.
        new("a-category-name-over-the-cut-is-cut", Label: new string('a', 80)),
        // 1253-1255: the service refuses the add, 1254 breaks, and the request ends
        // at the one 400 with no read behind it.
        new("a-category-the-add-is-refused", WriteRefused: true),
        // The same stopping point reached by a throw instead of a false.
        // `AddFolder` (344-358) catches nothing, so the throw escapes 1253 into
        // 1274's empty `catch` and the answer is the same 400 and not a 500 — which
        // is the whole of what separates this case from the one above, and from a
        // failure the cap layer would report instead of the handler.
        new("a-category-the-add-throws", WriteThrows: true),
        // 1257-1259: the add is answered and the double check reads nothing back,
        // which 1258 breaks on. Two calls and the same 400.
        new("a-category-the-read-back-is-missing", RowMissing: true),
        // The same read reached by a throw, which 1274 swallows the same way. The
        // real connector (630-648) catches everything and answers null, so this is
        // the handler's `catch` and not the connector's; both land on the 400, and
        // recording both is what says the 400 is the handler's and not the
        // connector's.
        new("a-category-the-read-back-throws", ReadThrows: true),
        // 1203-1208: the scene holds no presence for the agent. The 503 carries
        // `Retry-After: 60`, which is the header `CapAnswer` carries no field for
        // and the one Q951 owns on the product side.
        new("a-category-with-no-presence", Present: false),
        // 1204's second half: a presence the scene holds and has marked deleted.
        new("a-category-with-a-deleted-presence", Deleted: true),
        // 1197-1201: a region that registered no inventory service, and the one case
        // in the block that does not record the road it names. `Scene.InventoryService`
        // (636-652) throws rather than answering null, 1197 sits before the first
        // `try` (1213), and the throw lands in `SimpleStreamHandler.Handle`'s filterless
        // `catch` at 98 -- the `try` at 91 wraps 93-96, and 94 is the call, because 294
        // hands the method to the constructor at 48 that sets `m_processRequest`. That
        // catch sets a 500, writes no log line and lets 103 run, so `Handle` returns
        // normally into 711 with `RawBuffer` still null at 716's read: a zero-length 500.
        // `BaseHttpServer.HandleRequest`'s `catch` at 870 sits behind it and is never
        // reached, and 872's `LogError` is the one line the request would otherwise have
        // left. So 1197-1201's 501 is unreachable through a `Scene`, Ferroan answers 501
        // on that road because its inventory client is an `Option`, and the replay
        // excepts the case. `ObserveCategory`'s doc carries the whole of it.
        new("a-category-with-no-inventory-service", NoInventoryService: true),
        // 1192-1196: the handler checks the verb itself and not the registration,
        // which is why a GET over the registered path is a 404 of the handler's own.
        // The record cannot say that and the pin does: `BaseHttpServer` reaches the
        // simple-stream dispatch at 706-719 with no test of the method, and a response
        // no handler has touched defaults to `HttpStatusCode.OK`
        // (`OSHttpServer/HttpResponse.cs` 40, 57), so an unmatched path here answers a
        // 200 with an empty body and a 404 at this path is 1192's. The listener's own
        // 404s are the root path's (641) and the two LLSD/XMLRPC ones (1137, 1528),
        // none of which this path reaches.
        new("a-category-over-get", Method: "GET"),
        // 1215-1218's two roads and 1225-1250's four. Every one is the same 400 and
        // spends no request, which is what makes the group worth recording rather
        // than reading off the handler.
        new("a-category-body-that-is-not-llsd", Body: "not llsd at all"),
        new("a-category-body-that-is-an-array", Body: "<llsd><array><integer>1</integer></array></llsd>"),
        new("a-category-with-a-zero-folder-id", FolderId: NoUuid),
        new("a-category-with-an-empty-name", Label: ""),
        new("a-category-with-no-type", Body: CategoryBodyNoType),
        new("a-category-with-a-non-integer-type", Body: CategoryBodyStringType),
    ];

    /// <summary>
    /// Q948 review FIX 1: what the pinned
    /// <c>BunchOfCaps.CreateInventoryCategory</c> (1190-1278) answers over a real
    /// listener, a real <c>Caps</c> and a real presence, for one case.
    ///
    /// This is the one block in the oracle that hosts the bunch rather than
    /// invoking a scene method, and the reason is 161: the constructor's
    /// <c>RegisterHandlers()</c> registers every handler the bunch has, and
    /// <see cref="CategoryCap"/> among them at 293-294, so the method is reached
    /// over the wire through the pin's own dispatch and not by calling it. What the
    /// rig pays for that is a <c>BaseHttpServer</c> on a probed port, a
    /// <c>BunchOfCapsConfigOptions</c> — whose <c>ModelCost</c> stays null, because
    /// 1190-1278 never reads it and no registration does either — and a scene graph
    /// that answers <c>GetControllingClient</c>, which
    /// <c>Scene(RegionInfo)</c> builds at 1246 and <see cref="FixtureScene"/>
    /// therefore already has.
    ///
    /// The status, the headers and the body are the ones that went over the wire and
    /// not the ones a fake response object collected, because the review asks for
    /// the headers and the headers a viewer sees are the listener's. They are read off
    /// a socket and not through an <c>HttpClient</c> for the reason
    /// <see cref="CategorySend"/> records: an <c>HttpClient</c> re-renders the
    /// content type as <c>text/html; charset=UTF-8</c> with a space the listener does
    /// not write, and sorts the head alphabetically. The content type is the
    /// listener's own default (<c>OSHttpServer/HttpResponse.cs</c> 10), which is what
    /// Ferroan's <c>DEFAULT_MIME</c> carries, so the two agree and the comparison is
    /// real. The head's other lines are <c>Date</c>, <c>Content-Length</c>,
    /// <c>Connection: close</c> and <c>Server: OSWebServer</c> (316); the two 503s
    /// carry <c>Retry-After: 60</c> from 1207 between the connection line and
    /// <c>Server</c>, which is the one header 1207 writes and <c>CapAnswer</c> carries
    /// no field for. <c>Date</c> is placeholdered because it is the listener's clock
    /// and not a fact about the handler, and the cap path is placeholdered because
    /// <c>GetNewCapPath()</c> (166-169) draws it.
    ///
    /// One case does not record the road its own comment names, and the record is the
    /// witness. <c>a-category-with-no-inventory-service</c> is 1197's, the region that
    /// registered no inventory service, and the handler answers a 501 there &mdash; but
    /// <c>Scene.InventoryService</c> (<c>Scene.cs</c> 636-652) does not answer null, it
    /// throws <c>"No IInventoryService available."</c>, and <c>m_InventoryService</c> is
    /// assigned nowhere else on a <c>Scene</c> in the tree (only at 642, inside that
    /// getter). The throw escapes 1197 &mdash; the first <c>try</c> is 1213's &mdash; and
    /// is caught by <c>SimpleStreamHandler.Handle</c>'s own filterless <c>catch</c> at
    /// 98: 294 hands <c>CreateInventoryCategory</c> to the constructor at 48, which sets
    /// <c>m_processRequest</c>, so 93's test holds and 94 calls the handler inside the
    /// <c>try</c> at 91. That catch sets a 500 and writes no log line at all, 103 counts
    /// the request as handled, and <c>Handle</c> returns normally into 711, so
    /// <c>BaseHttpServer.HandleRequest</c>'s <c>catch (Exception e)</c> at 870 &mdash; the
    /// one that would have logged at 872 &mdash; is never reached. <c>RawBuffer</c> is
    /// still null at 716's read, so the answer over the wire is a zero-length 500 and
    /// 1197-1201's 501 is unreachable through a <c>Scene</c>. The head cannot tell the
    /// two catches apart, both being a zero-length 500; which one answered is read off
    /// <c>SimpleStreamHandler.cs</c> and not measured. Ferroan answers 501 on that road,
    /// because its inventory client is an <c>Option</c> and <c>None</c> is a state a
    /// region can really be in; the divergence is recorded and reported rather than fixed
    /// on either side, and is filed as TB484.
    /// </summary>
    static object ObserveCategory(CategoryCase c)
    {
        var config = new IniConfigSource();
        var info = new RegionInfo { RegionName = "Fixture" };
        info.RegionSettings.RegionUUID = RegionId;
        info.EstateSettings.ParentEstateID = EstateId;
        var scene = new FixtureScene(info, config);

        var rig = new Rig { Scene = scene, RecordElements = false };

        var agent = UUID.Parse(c.Agent);
        var inventoryService = InputProxy.For<IInventoryService>((m, a) => m switch
        {
            "AddFolder" => CategoryAddFolder(rig, (InventoryFolderBase)a[0], c),
            "GetFolder" => CategoryGetFolder(rig, (UUID)a[0], (UUID)a[1], c),
            _ => Unexpected(rig, m),
        });
        // 1197's read, and the only road to the 501: a region that registered no
        // inventory service answers null and the handler stops before the body.
        if (!c.NoInventoryService)
            scene.RegisterModuleInterface<IInventoryService>(inventoryService);
        // The presence constructor's own read, `ScenePresence.cs` 1208, which throws
        // a `NullReferenceException` on a scene with no user account service. The
        // create block's fake (2939) is the same one answering null, so 1209's test
        // fails and 1217 builds the presence with no account and a `GodController`
        // whose `UserLevel` is 0.
        scene.RegisterModuleInterface<IUserAccountService>(InputProxy.For<IUserAccountService>((m, a) => m switch
        {
            "GetUserAccount" => null,
            _ => Unexpected(rig, m),
        }));
        // 141's read, which the create block's `CreateAssets` answers too and this
        // one answers nothing at all: `Scene.AssetService` (609-624) throws rather
        // than returning null, so a block that hosts the bunch has to register an
        // asset service even though `CreateInventoryCategory` never reads one. Every
        // method fails the run through `Unexpected`.
        scene.RegisterModuleInterface<IAssetService>(InputProxy.For<IAssetService>((m, a) => Unexpected(rig, m)));
        rig.Events = new EventQueueGetModule();
        rig.Queue = NewQueue(rig);

        if (c.Present || c.Deleted)
        {
            AddPresence(scene, Client(rig, agent, "Fixture Category", "Fixture"));
            if (c.Deleted)
            {
                // 1204's second half, and the only way to reach it without
                // disposing the presence the graph still answers: `IsDeleted` has a
                // public getter and a `protected internal` setter
                // (`EntityBase.cs` 90), and the one assignment in the tree is
                // `ScenePresence.Dispose`'s at 1282.
                var presence = scene.GetScenePresence(agent);
                if (presence is null)
                    throw new InvalidOperationException("the scene graph answered no presence");
                var deleted = presence.GetType().GetProperty("IsDeleted");
                if (deleted is null)
                    throw new InvalidOperationException("the presence has no IsDeleted");
                deleted.GetSetMethod(true).Invoke(presence, [true]);
            }
        }

        // The document the case is about, which is not always what goes over the
        // wire: `CategorySend` carries it only on a POST, so the one GET case sends
        // no body at all and its record reads `posted` back off the wire below
        // rather than claiming this document left.
        string document = string.IsNullOrEmpty(c.Body)
            ? CategoryBody(c.FolderId, c.ParentId, c.Label, c.Type)
            : c.Body;

        using var listener = CategoryListener.Start();
        var caps = new Caps(
            listener.Server, "127.0.0.1", (uint)listener.Port, "/CAPS/", agent, "Fixture");
        var bunch = new BunchOfCaps(scene, agent, caps, new BunchOfCapsConfigOptions());

        // The registration, witnessed through the registry the constructor filled
        // and not through a path guessed at. The guard is not ceremony:
        // `RegisterInventoryServiceHandlers` (241-300) wraps its whole body in a
        // `catch` that logs, so a registration that threw would leave the cap
        // unregistered and the listener answering a 404 of its own — the same status
        // 1192-1196 gives a non-POST — and nothing below would tell the two apart.
        if (!caps.CapsHandlers.ContainsCap(CategoryCap))
            throw new InvalidOperationException(
                $"the bunch registered {caps.CapsHandlers.Caps.Length} caps and not {CategoryCap}");
        string path = caps.CapsHandlers.GetCapsLocalPaths()[CategoryCap];

        Guid drawn = default;
        bool pathIsDrawn = path.Length == 37
            && path[0] == '/'
            && Guid.TryParseExact(path[1..], "D", out drawn);

        CategoryWire wire = CategorySend(listener.Port, path, c.Method, document);
        // The listener's own clock, written on every reply at
        // `OSHttpServer/HttpResponse.cs` 254, and the only header in the set that
        // is not a fact about the handler.
        string[] headers = wire.Headers
            .Select(line => line.StartsWith("Date:", StringComparison.Ordinal)
                ? "Date: «date»"
                : line)
            .ToArray();

        return new
        {
            // What went over the wire, read back off the send below and not rebuilt
            // from the four terms: the replay posts these bytes, so a method the
            // sender puts no body on records nothing and the request compared is
            // the request the pin's listener received.
            posted = wire.Posted,
            path = pathIsDrawn ? "«path»" : path,
            pathIsDrawn,
            pathVersion = pathIsDrawn ? drawn.Version : 0,
            // The status line, split on the two spaces it has.
            version = wire.Version,
            status = wire.Status,
            reason = wire.Reason,
            // The head's header lines, in the order and the spelling the listener
            // wrote them: `Date`, `Content-Length`, `Content-Type`, then the
            // connection line the status switch chose (268-289), then whatever
            // `m_headers` carries that the switch does not skip -- `Retry-After: 60`
            // on the two 503s -- and `Server: OSWebServer` last (316).
            headers,
            body = wire.Body,
            bodyLength = wire.BodyLength,
            calls = rig.Calls.ToArray(),
            threw = rig.Threw,
            folders = rig.FolderWrites.Select(DescribeFolderWrite).ToArray(),
        };
    }

    /// <summary>
    /// Q948 review FIX 1: one reply as it came off the socket.
    /// <see cref="Headers"/> holds the head's header lines exactly as the listener
    /// wrote them -- <c>Name: value</c>, in the head's own order, neither sorted nor
    /// re-rendered -- and <see cref="Version"/>, <see cref="Status"/> and
    /// <see cref="Reason"/> are the status line split on the two spaces it has.
    /// <see cref="BodyLength"/> is the body's length in bytes and not in characters.
    /// <see cref="Posted"/> is the one component that is not the reply: the bytes
    /// <see cref="CategorySend"/> wrote as the request's own body, carried back so
    /// the record's `posted` is what went over the wire and not a second computation
    /// standing beside the send that could drift from it.
    /// </summary>
    sealed record CategoryWire(
        string Version,
        int Status,
        string Reason,
        string[] Headers,
        string Body,
        int BodyLength,
        string Posted);

    /// How long one blocking read or write on <see cref="CategorySend"/>'s socket may
    /// wait for the listener, the same twenty seconds <c>AddResponder</c> gives the
    /// connector's own side. It bounds one call and not the whole reply, so the two
    /// shapes that stall inside <see cref="ReadReply"/> -- and the write of a posted
    /// body -- are refused here and not by the 64 rounds, and an elapsed wait
    /// surfaces as the <c>IOException</c> the stream throws for a connection that
    /// died mid-read.
    const int SocketMilliseconds = 20000;

    /// <summary>
    /// Q948 review FIX 1: one request over a loopback socket to the listener the
    /// bunch registered on, and the reply split into its head and its body.
    ///
    /// A socket and not an <c>HttpClient</c>, for one reason and it is the whole of
    /// the reason. <c>HttpResponse.GetHeaders</c> writes
    /// <c>Content-Type: {m_contentType ?? DefaultContentType}</c>
    /// (<c>OSHttpServer/HttpResponse.cs</c> 262) and the default is
    /// <c>text/html;charset=UTF-8</c> (10), with no space after the semicolon;
    /// <c>HttpClient</c> parses that into a <c>MediaTypeHeaderValue</c> whose
    /// <c>ToString()</c> renders <c>text/html; charset=UTF-8</c>. One space, on the
    /// one header <c>CapAnswer</c> does carry a field for and therefore the one Q951
    /// compares against Ferroan's <c>DEFAULT_MIME</c> -- so a record taken through
    /// <c>HttpClient</c> would report a divergence neither side has. The same parse
    /// also re-sorts the head alphabetically, which loses the order the handler
    /// writes it in, and drops the status line's version.
    ///
    /// The framing is what a viewer sends: the method, the path, HTTP/1.1, a
    /// <c>Host</c>, and for a POST a <c>Content-Length</c> and the body. A GET
    /// carries neither, which is what <c>HttpClient</c> sent for the same case, and
    /// it is why the 404 the GET case records is the handler's and not the
    /// listener's. The bytes written are the record's `posted` and not the
    /// document the case builds, so the one case whose method carries no body
    /// records none.
    ///
    /// <c>Connection: close</c> does two jobs. It keeps the
    /// <c>Keep-Alive:timeout=…, max=…</c> pair out of the reply -- the status switch
    /// (268-289) writes that pair only when the connection context says keep-alive,
    /// and its <c>else</c> writes the <c>Connection: close</c> the record carries --
    /// and it is the reason <see cref="ReadReply"/> has something to stop on.
    /// <c>AddResponder</c> asks the same of the connector's own answers for the same
    /// reason.
    /// </summary>
    static CategoryWire CategorySend(int port, string path, string method, string document)
    {
        // The framing test lives here and not in the caller, because the record's
        // `posted` is read back off `body` at the return below. A second copy of
        // the test standing in `ObserveCategory` is how the record came to claim a
        // body the one GET case never sent.
        byte[] body = method.Equals("POST", StringComparison.Ordinal)
            ? Encoding.UTF8.GetBytes(document)
            : Array.Empty<byte>();

        StringBuilder request = new($"{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n");
        if (body.Length != 0)
            request.Append($"Content-Length: {body.Length}\r\n");
        request.Append("Connection: close\r\n\r\n");
        byte[] head = Encoding.UTF8.GetBytes(request.ToString());

        using var client = new TcpClient();
        client.ReceiveTimeout = SocketMilliseconds;
        client.SendTimeout = SocketMilliseconds;
        client.Connect(IPAddress.Loopback, port);
        using NetworkStream stream = client.GetStream();
        stream.Write(head);
        if (body.Length != 0)
            stream.Write(body);
        stream.Flush();

        byte[] raw = ReadReply(stream);
        int split = HeadSplit(raw);
        if (split < 0)
            throw new InvalidOperationException("the listener sent no blank line after its head");

        string[] lines = Encoding.UTF8.GetString(raw, 0, split).Split("\r\n", StringSplitOptions.None);
        string[] statusLine = lines[0].Split(' ', 3);
        if (statusLine.Length < 2 || !int.TryParse(statusLine[1], NumberStyles.None, CultureInfo.InvariantCulture, out int status))
            throw new InvalidOperationException($"the status line is not a status line: {lines[0]}");

        return new CategoryWire(
            statusLine[0],
            status,
            statusLine.Length > 2 ? statusLine[2] : string.Empty,
            lines[1..],
            Encoding.UTF8.GetString(raw, split + 4, raw.Length - split - 4),
            raw.Length - split - 4,
            Encoding.UTF8.GetString(body));
    }

    /// <summary>
    /// Q948 review FIX 1: read one reply off <paramref name="stream"/> -- the head up
    /// to the blank line, then exactly the <c>Content-Length</c> that head names.
    ///
    /// Stopping on the length and not on the end of the stream is deliberate: the
    /// listener closes the socket after a <c>Connection: close</c> reply, but a read
    /// that waited for that would hang on a listener that did not, and the length is
    /// what the reply itself promises (<c>OSHttpServer/HttpResponse.cs</c> 258-260).
    /// A head with no <c>Content-Length</c> at all -- none of the seventeen is missing
    /// one -- answers the head and an empty body rather than hanging the run.
    ///
    /// The bound is 64 rounds of 8 KiB, which is 512 KiB against a largest recorded
    /// body of 247 bytes, and what it bounds is a reply that keeps arriving and never
    /// completes. The two shapes that do not loop are blocked reads: a listener that
    /// never answers and a head that declares a length its body never reaches both
    /// wait in <c>stream.Read</c> and never hand the loop a round to bound, so
    /// <see cref="CategorySend"/> sets <see cref="SocketMilliseconds"/> on the socket
    /// and each of them ends the run on an <c>IOException</c> instead.
    /// </summary>
    static byte[] ReadReply(NetworkStream stream)
    {
        using var read = new MemoryStream();
        byte[] scratch = new byte[8192];
        for (int round = 0; round < 64; round++)
        {
            int got = stream.Read(scratch, 0, scratch.Length);
            if (got == 0)
                break;
            read.Write(scratch, 0, got);
            byte[] soFar = read.ToArray();
            int split = HeadSplit(soFar);
            if (split < 0)
                continue;
            long promised = ContentLengthOf(Encoding.Latin1.GetString(soFar, 0, split));
            if (soFar.Length >= split + 4 + promised)
                return soFar;
        }
        return read.ToArray();
    }

    /// <summary>
    /// Q948 review FIX 1: the byte index of the CRLF CRLF that ends an HTTP head, or
    /// -1 while the head is still arriving.
    /// </summary>
    static int HeadSplit(byte[] raw)
    {
        for (int i = 0; i + 3 < raw.Length; i++)
        {
            if (raw[i] == (byte)'\r' && raw[i + 1] == (byte)'\n'
                && raw[i + 2] == (byte)'\r' && raw[i + 3] == (byte)'\n')
                return i;
        }
        return -1;
    }

    /// <summary>
    /// Q948 review FIX 1: the <c>Content-Length</c> a head promises, zero when it
    /// names none. The head is read as Latin-1 because every byte of it is ASCII
    /// here and a Latin-1 decode cannot throw on one, which a UTF-8 decode of a
    /// half-arrived multi-byte sequence would.
    /// </summary>
    static long ContentLengthOf(string head)
    {
        foreach (string line in head.Split("\r\n", StringSplitOptions.None))
        {
            if (!line.StartsWith("Content-Length:", StringComparison.OrdinalIgnoreCase))
                continue;
            string value = line["Content-Length:".Length..].Trim();
            if (long.TryParse(value, NumberStyles.None, CultureInfo.InvariantCulture, out long length))
                return length;
        }
        return 0;
    }

    /// <summary>
    /// Q948 review FIX 1: 1253's <c>AddFolder</c>. The row is recorded as it was
    /// handed over, which is 1252's — built from the body's four terms and the caps'
    /// agent id — and the call term goes in under <see cref="Rig.WriteGate"/>'s lock
    /// for the reason <see cref="FolderWrite"/> records. A refusal answers false,
    /// which 1254 breaks on, and a throw escapes into 1274's empty <c>catch</c>
    /// because the connector behind it (344-358) catches nothing.
    ///
    /// The row is stored nowhere. <see cref="CategoryGetFolder"/> answers the row the
    /// case names whatever the add did, which is what keeps the read-back different
    /// from the request; a fake that kept what it was given would answer the row
    /// 1252 built and a reply over it would pass.
    /// </summary>
    static bool CategoryAddFolder(Rig rig, InventoryFolderBase folder, CategoryCase c)
    {
        lock (rig.WriteGate)
        {
            rig.FolderWrites.Add(folder);
            rig.Calls.Add("addFolder");
        }
        if (c.WriteThrows) throw new InvalidOperationException("the fixture's write failed");
        return !c.WriteRefused;
    }

    /// <summary>
    /// Q948 review FIX 1: 1257's double check, over the six fields the connector
    /// reads back (<c>XInventoryServicesConnector.cs</c> 630-648). The row answers
    /// the case and not the add, its owner is the principal 1257 asked for — which is
    /// the caps' agent and what 1252 wrote as the owner — and a missing row answers
    /// null, which 1258 breaks on.
    /// </summary>
    static InventoryFolderBase CategoryGetFolder(
        Rig rig, UUID principal, UUID id, CategoryCase c)
    {
        rig.Calls.Add($"getFolder:{id}");
        if (c.RowMissing) return null;
        if (c.ReadThrows) throw new InvalidOperationException("the fixture's read failed");
        return new InventoryFolderBase(
            id, c.ReadName, principal, c.ReadType, UUID.Parse(c.ReadParentId), 1);
    }

    /// <summary>
    /// Q948 review FIX 1: a loopback port nothing is listening on, asked for by
    /// binding a throwaway listener and reading the port back.
    ///
    /// The port has to be asked for and not handed over. <c>BaseHttpServer.Port</c>
    /// (139) returns the port the constructor was given — <c>m_port</c> (113) is a
    /// <c>uint</c> field assigned at 157, 163 and 195 with no check on it — and
    /// <c>OSHttpServer.OSHttpListener</c> exposes no accessor for the one it bound:
    /// <c>m_port</c> (15) is <c>private readonly</c> and the only thing that reads it
    /// is the log line at 112/114, which reaches a writer only when
    /// <c>DebugLevel &gt; 0</c> (1998). Handing over 0 would work — <c>Start</c> (234)
    /// builds <c>new TcpListener(m_address, m_port)</c> at 239, and a
    /// <c>TcpListener</c> on port 0 asks the system for an ephemeral one — but the port
    /// it then holds cannot be read back and the caller needs it to connect. Nothing
    /// rejects a port: the <c>&lt;exception&gt;Port must be a positive
    /// number.&lt;/exception&gt;</c> above the protected constructor at 37, and the
    /// three <c>Create</c> factories at 73, 78 and 83 which merely <c>new</c>, are the
    /// only places the words appear.
    /// </summary>
    static int FreePort()
    {
        var probe = new TcpListener(IPAddress.Loopback, 0);
        probe.Start();
        try
        {
            return ((IPEndPoint)probe.LocalEndpoint).Port;
        }
        finally
        {
            probe.Stop();
        }
    }

    /// <summary>
    /// Q948 review FIX 1: a started <c>BaseHttpServer</c> on loopback, and the port
    /// it holds.
    ///
    /// The bind retries because the probe closes before the server opens, and a port
    /// is free until it is not. <c>Start(false, false)</c> and not
    /// <c>Start()</c>: the second argument is the poll pool, whose manager is a
    /// static (56) that the first case would start and no case would stop, and the
    /// bunch registers no poll handler, so the pool serves nothing here.
    /// </summary>
    sealed class CategoryListener : IDisposable
    {
        private CategoryListener(BaseHttpServer server, int port)
        {
            Server = server;
            Port = port;
        }

        public BaseHttpServer Server { get; }

        public int Port { get; }

        public static CategoryListener Start()
        {
            for (int attempt = 0; ; attempt++)
            {
                int candidate = FreePort();
                var server = new BaseHttpServer((uint)candidate)
                {
                    ListenIPAddress = IPAddress.Loopback,
                };
                try
                {
                    server.Start(false, false);
                    return new CategoryListener(server, candidate);
                }
                catch (SocketException) when (attempt < 8)
                {
                    // Somebody took the port between the probe and the bind.
                }
            }
        }

        public void Dispose() => Server.Stop();
    }

    /// <summary>
    /// Q912: <c>InventoryService.AddItem(item)</c> (616, 652). A row that is
    /// refused is recorded as the call and stored nowhere, because at the pin the
    /// refusal is the whole of the answer and 1779-1785 turns it into the dialog
    /// module's alert; the give's own fake seats a copy and keeps it, which is what
    /// its walk reads back.
    /// </summary>
    static bool EditAddItem(Rig rig, Dictionary<UUID, InventoryItemBase> items, InventoryItemBase item, bool refuse)
    {
        rig.Calls.Add("addItem");
        if (refuse) return false;
        rig.Added.Add(item);
        items[item.ID] = item;
        return true;
    }

    /// <summary>
    /// Q912: <c>Scene.AddInventoryItem</c>'s two folder lookups (628-650), which a
    /// copy or a link reaches when the packet's folder is nil or the service refused
    /// the add. The give's own two carry a <c>Case</c>'s refusal flags and are left
    /// alone; these answer a folder every time, because no Q912 case refuses both,
    /// and the call string is the give's so a reader can compare the two.
    /// </summary>
    static InventoryFolderBase EditFolderForType(Rig rig, UUID principal, FolderType type)
    {
        rig.Calls.Add($"folderForType:{(int)type}");
        return new InventoryFolderBase(ObjectFolder, "objects", principal, UUID.Zero);
    }

    static InventoryFolderBase EditRootFolder(Rig rig, UUID principal)
    {
        rig.Calls.Add("rootFolder");
        return new InventoryFolderBase(RootFolder, "root", principal, UUID.Zero);
    }

    /// <summary>
    /// Q912: <c>Scene.ChangePlacement</c>'s 680 read of the fallback folder's own
    /// parent, the one 684-685's <c>" under "</c> clause names. The call string is
    /// the give's and the response rig's <c>getFolder</c>, for the reason
    /// <see cref="EditFolderForType"/> records.
    ///
    /// The folder it answers is invented, and <see cref="EditParentFolderName"/>
    /// records why: the fallback a link reaches is the root
    /// <see cref="EditRootFolder"/> builds, whose <c>ParentID</c> is
    /// <c>UUID.Zero</c>, so a real inventory tree has no folder there and the pin
    /// would take 684's <c>null</c> branch. Answering one is what witnesses the
    /// clause, and the name says the fake is standing in for a read rather than
    /// reading like a folder a shipped service returned. The folder's id is not
    /// recorded anywhere — 680's result is used for its <c>Name</c> at 685 and for
    /// nothing else — so only the text reaches the recording.
    /// </summary>
    static InventoryFolderBase EditGetFolder(Rig rig, UUID principal)
    {
        rig.Calls.Add("getFolder");
        return new InventoryFolderBase(EditParentFolder, EditParentFolderName, principal, UUID.Zero);
    }

    /// <summary>
    /// Q912: the rig's <c>IDialogModule</c>, which 1781 reaches when
    /// <c>AddInventoryItem</c> answered false. The real
    /// <c>DialogModule.SendAlertToUser(IClientAPI, string)</c> forwards to
    /// <c>SendAgentAlertMessage(text, false)</c>, which is the door Ferroan's viewer
    /// alert takes, so the recording carries the alert's own text under the same
    /// name the viewer's alerts are recorded under.
    /// </summary>
    static IDialogModule EditDialog(Rig rig) => InputProxy.For<IDialogModule>((m, a) => m switch
    {
        "SendAlertToUser" => Note(rig.AgentAlerts, rig.Calls, "agentAlert", (string)a[1]),
        _ => Unexpected(rig, m),
    });

    /// <summary>
    /// Q912: the rig's <c>ILibraryService</c>. <c>Scene.CopyInventoryItem</c> reads
    /// it at 1599-1601 before the agent's own inventory and at 1621-1623 to choose
    /// the arm. The walk is the pin's own <c>InventoryFolderImpl.FindItem</c>
    /// (<c>Source/OpenSim.Framework/InventoryFolderImpl.cs</c> 171-189), so the row
    /// is seated in the root folder's <c>Items</c> and the real method finds it. The
    /// three property reads are not service calls and are not recorded in `calls`.
    /// </summary>
    static ILibraryService EditLibrary(Rig rig, UUID owner, EditRow row)
    {
        var root = new InventoryFolderImpl(
            new InventoryFolderBase(EditLibraryRoot, "Library", owner, (short)FolderType.Root, UUID.Zero, 1));
        var item = EditItem(row);
        root.Items[item.ID] = item;
        return InputProxy.For<ILibraryService>((m, a) => m switch
        {
            "get_LibraryRootFolder" => root,
            "GetItem" => item.ID.Equals((UUID)a[0]) ? item : null,
            "GetAllFolders" => new Dictionary<UUID, InventoryFolderImpl> { [EditLibraryRoot] = root },
            "GetMultipleItems" => null,
            _ => Unexpected(rig, m),
        });
    }

    /// <summary>
    /// One row of the fake's store, or of the library's. Its folder is a constant
    /// because no Q912 path reads a source's folder: an update's folder move is
    /// commented out at 1125-1126 and a copy's and a link's folder comes from the
    /// packet (1626, 1639, 1838).
    /// </summary>
    static InventoryItemBase EditItem(EditRow row) => new(UUID.Parse(row.ItemId), UUID.Parse(row.Owner))
    {
        AssetID = UUID.Parse(row.AssetId),
        AssetType = row.AssetType,
        InvType = row.InvType,
        Folder = EditFolderA,
        Name = row.Name,
        Description = row.Description,
        CurrentPermissions = row.CurrentPermissions,
        BasePermissions = row.BasePermissions,
        NextPermissions = row.NextPermissions,
        EveryOnePermissions = row.EveryOnePermissions,
        GroupPermissions = row.GroupPermissions,
        Flags = row.Flags,
        SaleType = row.SaleType,
        SalePrice = row.SalePrice,
        CreatorId = row.CreatorId,
        CreatorData = row.CreatorData,
        ExperienceID = UUID.Parse(row.ExperienceId),
        CreationDate = row.CreationDate,
        GroupID = UUID.Parse(row.GroupId),
        GroupOwned = false,
    };

    /// <summary>
    /// One item the fake holds after the call, under the names
    /// <c>GenerateBulkUpdateItemDataBlock</c> (2804-2841) and the Rust replay use.
    /// The id is the row's own and not a generated one, so this carries it where
    /// <c>DescribeItem</c> carries the fact that the give's is not.
    /// </summary>
    static object DescribeStored(InventoryItemBase item) => new
    {
        id = item.ID.ToString(),
        assetId = item.AssetID.ToString(),
        folder = item.Folder.ToString(),
        owner = item.Owner.ToString(),
        name = item.Name,
        description = item.Description,
        assetType = item.AssetType,
        invType = item.InvType,
        creatorId = item.CreatorId,
        creatorData = item.CreatorData,
        currentPermissions = item.CurrentPermissions,
        basePermissions = item.BasePermissions,
        nextPermissions = item.NextPermissions,
        everyOnePermissions = item.EveryOnePermissions,
        groupPermissions = item.GroupPermissions,
        flags = item.Flags,
        groupId = item.GroupID.ToString(),
        groupOwned = item.GroupOwned,
        saleType = (int)item.SaleType,
        salePrice = item.SalePrice,
        // The two the run's clock decides, as `DescribeItem` records them: 1121
        // stamps a zero creation date with the run's own time, so neither this nor
        // a raw value survives a second run.
        creationDateIsNow = Math.Abs(item.CreationDate - Now) <= 5,
        creationDateFromSource = item.CreationDate == FixedDate,
        experienceId = item.ExperienceID.ToString(),
    };

    /// <summary>
    /// One item <c>CreateNewInventoryItem</c>'s private core (1745-1786) built, for
    /// a copy's or a link's reply. Its id is <c>UUID.Random()</c> at 1756, so — as
    /// the give's copies' are — the recording carries the fact that it is a fresh
    /// version 4 and not the value, and the creation date is
    /// <c>Util.UnixTimeSinceEpoch()</c> at 1629, 1642 and 1841 and so is a fact too.
    /// </summary>
    static object DescribeNew(InventoryItemBase item) => new
    {
        idGenerated = item.ID.Guid.Version == 4,
        assetId = item.AssetID.ToString(),
        folder = item.Folder.ToString(),
        owner = item.Owner.ToString(),
        name = item.Name,
        description = item.Description,
        assetType = item.AssetType,
        invType = item.InvType,
        creatorId = item.CreatorId,
        creatorData = item.CreatorData,
        currentPermissions = item.CurrentPermissions,
        basePermissions = item.BasePermissions,
        nextPermissions = item.NextPermissions,
        everyOnePermissions = item.EveryOnePermissions,
        groupPermissions = item.GroupPermissions,
        flags = item.Flags,
        // 1751-1771's initializer names none of these four, so a copy or a link
        // carries the type's own zeros whatever its source had.
        groupId = item.GroupID.ToString(),
        groupOwned = item.GroupOwned,
        saleType = (int)item.SaleType,
        salePrice = item.SalePrice,
        creationDateIsNow = Math.Abs(item.CreationDate - Now) <= 5,
        experienceId = item.ExperienceID.ToString(),
    };

    /// <summary>
    /// Q854 (P5.101): the events <c>Scene.SubscribeToClientInventoryEvents</c>
    /// (<c>Source/OpenSim.Region.Framework/Scenes/Scene.cs</c> 3670-3690) binds a
    /// client's inventory handlers to, sorted, each without its <c>add_</c>
    /// prefix. This is the recording behind the row's flags packet.
    ///
    /// <c>ChangeInventoryItemFlags</c> (271) is declared on <c>IClientAPI</c>
    /// (<c>Source/OpenSim/Framework/Interfaces/IClientAPI.cs</c> 1018) and
    /// invoked by <c>LLClientView.HandleChangeInventoryItemFlags</c>
    /// (11647-11655), which returns when the event has no subscriber — and
    /// nothing in the pin subscribes it, the eighteen events listed here being
    /// the whole of <c>SubscribeToClientInventoryEvents</c>. So the packet is
    /// dead at the pin and no viewer is told, and Ferroan's parity answer is no
    /// arm for it. Recording the subscription list rather than leaving that to a
    /// grep is what makes the claim checkable: a pin move that subscribes the
    /// event changes this array and fails the replay.
    /// </summary>
    static string[] InventorySubscriptions()
    {
        var bound = new List<string>();
        var config = new IniConfigSource();
        var info = new RegionInfo { RegionName = "Fixture" };
        info.RegionSettings.RegionUUID = RegionId;
        var scene = new FixtureScene(info, config);
        // The field a real region's constructor installs (Scene.cs 885) and the
        // rig's one-argument base does not; see FixtureScene.
        scene.SeedAsyncInventorySender();
        var client = InputProxy.For<IClientAPI>((m, a) =>
        {
            if (m.StartsWith("add_", StringComparison.Ordinal))
            {
                bound.Add(m["add_".Length..]);
                return null;
            }
            if (m.StartsWith("remove_", StringComparison.Ordinal)) return null;
            throw new InvalidOperationException(
                "the inventory subscription read something other than an event: " + m);
        });
        scene.SubscribeToClientInventoryEvents(client);
        return [.. bound.OrderBy(x => x, StringComparer.Ordinal)];
    }

    /// <summary>The packet's binary bucket: the asset type byte and the item id.</summary>
    static byte[] Bucket(Case c)
    {
        if (c.GiveFolder) return FolderBucket(c);
        var bucket = new byte[Math.Max(c.BucketLength, 0)];
        if (bucket.Length == 0) return bucket;
        bucket[0] = c.BucketType;
        if (bucket.Length < 17) return bucket;
        (c.ZeroItemId ? UUID.Zero : SourceItem).ToBytes(bucket, 1);
        return bucket;
    }

    /// <summary>
    /// Q626: the folder bucket <c>InventoryTransferModule.cs</c> 178-195 reads.
    /// The asset type byte is <c>Folder</c>, the folder id sits at offset 1, and
    /// — unless the case narrows it — one 17-byte chunk per top item, each a
    /// type byte and the item id, which the 190-195 loop reads into the id set
    /// so the top's items are given through the item path. A zero folder id is
    /// the module's own refusal (181-185); a single-id bucket is seventeen bytes,
    /// so the top's items are not named and not given; a twenty-byte bucket
    /// carries a trailing partial chunk the gate's <c>Length >= 34 &amp;&amp;
    /// Length % 17 == 0</c> refuses, leaving the id set the folder alone.
    /// </summary>
    static byte[] FolderBucket(Case c)
    {
        var head = new byte[17];
        head[0] = (byte)AssetType.Folder;
        (c.ZeroFolderId ? UUID.Zero : GivenFolder).ToBytes(head, 1);
        if (c.ZeroFolderId || c.SingleIdBucket) return head;
        if (c.TrailingPartialBucket)
        {
            // A type byte and two id bytes: a partial chunk the gate refuses.
            var partial = new byte[17];
            partial[0] = (byte)AssetType.Object;
            FolderItemA.ToBytes(partial, 1);
            var bucket = new byte[20];
            Buffer.BlockCopy(head, 0, bucket, 0, 17);
            Buffer.BlockCopy(partial, 0, bucket, 17, 3);
            return bucket;
        }
        // The multi-id bucket: both top items named, two chunks past the folder.
        var result = new byte[51];
        Buffer.BlockCopy(head, 0, result, 0, 17);
        Buffer.BlockCopy(ItemChunk(FolderItemA), 0, result, 17, 17);
        Buffer.BlockCopy(ItemChunk(FolderItemB), 0, result, 34, 17);
        return result;
    }

    /// <summary>One 17-byte id chunk: the item's asset type and its id.</summary>
    static byte[] ItemChunk(UUID itemId)
    {
        var chunk = new byte[17];
        chunk[0] = (byte)AssetType.Object;
        itemId.ToBytes(chunk, 1);
        return chunk;
    }

    static IClientAPI Client(Rig rig, UUID agent, string name, string first) =>
        InputProxy.For<IClientAPI>((m, a) =>
        {
            switch (m)
            {
                case "get_AgentId": return agent;
                case "get_Name": return name;
                case "get_FirstName": return first;
                case "get_LastName": return "Resident";
                case "get_Scene": return rig.Scene;
                case "get_StartFar": return 80f;
                case "get_StartPos": return Position;
                case "get_IsActive": return true;
                case "get_IsDeleted": return false;
                // Q941: 686 on the client's own writer where the case has one, so
                // the slash 3236-3237 prepends and the `StringToBytes256` cut at
                // 3241 are the pin's and not this file's reading of them. The text
                // recorded beside it is the argument's, which is what 3232 received.
                case "SendAgentAlertMessage":
                    if (rig.Writer is not null && a.Length > 1 && a[1] is bool alertModal)
                        rig.Writer.SendAgentAlertMessage((string)a[0], alertModal);
                    return Note(rig.AgentAlerts, rig.Calls, "agentAlert", (string)a[0]);
                case "SendAlertMessage": return Note(rig.Alerts, rig.Calls, "alert", (string)a[0]);
                // Q665: the folder branch of a decline or a task accept calls
                // the two-argument overload with the folder's own id as the
                // transaction (384, 339); the offer's folder give calls the
                // one-argument form and the pin draws a random one, which the
                // rig replaces with its sentinel. `BulkUpdate` reads `a[1]`.
                //
                // Q912: `LLClientView` declares a second overload of this name,
                // `(InventoryFolderBase[] folders, InventoryItemBase[] items)`
                // (13618-13700), which `Scene.ChangePlacement`'s 682 reaches. `a.Length`
                // cannot tell the two apart, because 2843's second parameter is
                // optional and arrives as one argument in the offer's folder give and
                // two in Q665's, while 13618's is always two; the first argument's own
                // type does. Casting the array to `InventoryNodeBase` would throw an
                // `InvalidCastException` out of the pin's 682 and take the case with it.
                case "SendBulkUpdateInventory":
                    if (a[0] is InventoryFolderBase[] placementFolders)
                    {
                        // Q941: 682 on the client's own writer where the case has
                        // one. What it enqueues is drained through `Placehold` by
                        // the observer and recorded as `placementBodies`. The bytes
                        // stay out of `ObserveElementCrc` because 13685-13692 masks
                        // with `PermissionMask.All` and not the `BulkFullMask` that
                        // check recomputes over, so a byte from 13699 would land in
                        // `crc.mismatched` and stale what that block witnesses; they
                        // go through `ObservePlacementCrc` below instead, which
                        // recomputes at `PermissionMask.All` and counts into
                        // `crc.placementElement`. See `WriterHarness`.
                        if (rig.Writer is not null && a.Length > 1 && a[1] is InventoryItemBase[] placed)
                        {
                            // The depth 681's element left the queue at, so what is
                            // observed below is the one 13699 enqueues and nothing an
                            // earlier writer put there.
                            int before = rig.Queue.Count;
                            rig.Writer.SendBulkUpdateInventory(placementFolders, placed);
                            ObservePlacementCrc(rig, before, placed);
                        }
                        return BulkUpdateArrays(rig);
                    }
                    return BulkUpdate(rig, (InventoryNodeBase)a[0], agent, a);
                // Q665: the item branch of a decline or a task accept sends the
                // moved item's create-update (371, 325), with callback id 0.
                case "SendInventoryItemCreateUpdate": return CreateUpdate(rig, (InventoryItemBase)a[0], (uint)a[1]);
                case "SendInstantMessage": return RecipientMessage(rig, (GridInstantMessage)a[0]);
                // Q941: 681 on the client's own writer where the case has one, so
                // 13570-13586's loop runs over the pin's own ids and its own
                // `SessionId` and the element it ends in is the pin's. The call
                // string is recorded as before, because that is what the replay
                // compares and what the other six cases carry.
                case "SendRemoveInventoryItems":
                    if (rig.Writer is not null && a[0] is UUID[] removed)
                        rig.Writer.SendRemoveInventoryItems(removed);
                    rig.Calls.Add("removeInventoryItems");
                    return null;
                case "RefreshGroupMembership": return null;
                case "add_OnInstantMessage":
                    rig.InstantMessage = (Delegate)a[0];
                    return null;
                case "remove_OnInstantMessage": return null;
                default:
                    // A presence subscribes to many client events; those are
                    // wiring, not observations, and carry no value here.
                    if (m.StartsWith("add_", StringComparison.Ordinal) || m.StartsWith("remove_", StringComparison.Ordinal))
                        return null;
                    return Unexpected(rig, m);
            }
        });

    static InventoryItemBase GetItem(Rig rig, Dictionary<UUID, InventoryItemBase> items, UUID id)
    {
        rig.Calls.Add("getItem");
        return items.TryGetValue(id, out var item) ? item : null;
    }

    static bool AddItem(Rig rig, Dictionary<UUID, InventoryItemBase> items, Case c, InventoryItemBase item)
    {
        rig.Calls.Add("addItem");
        if (c.GiveFolder)
        {
            // Q626: the folder give stores an item copy. The pin drew a random
            // id and stamped its own creation date, so the rig replaces both
            // with sentinels — the walk's recorded packets are then the same on
            // every run — and seats the copy under the new folder the give
            // passed as `recipientFolderId`, so the walk reads it back. The
            // pin discards AddItem's answer here, so this is always true.
            item.ID = ItemSentinel(rig.ItemSeq++);
            item.CreationDate = FixedDate;
            rig.FolderItems.Add(item);
            Store(rig.RecipientContent, item.Folder).Items.Add(item);
            return true;
        }
        rig.Added.Add(item);
        if (c.AddItemFails) return false;
        items[item.ID] = item;
        return true;
    }

    static bool DeleteItems(Rig rig, UUID principal, List<UUID> ids)
    {
        rig.Calls.Add("deleteItems");
        rig.Deleted.AddRange(ids.Select(id => $"{principal}:{id}"));
        return true;
    }

    static InventoryFolderBase FolderForType(Rig rig, Case c, UUID principal, FolderType type)
    {
        rig.Calls.Add($"folderForType:{(int)type}");
        if (c.NoFolderForType) return null;
        return new InventoryFolderBase(ObjectFolder, "objects", principal, UUID.Zero);
    }

    static InventoryFolderBase RootFolderCall(Rig rig, Case c, UUID principal)
    {
        rig.Calls.Add("rootFolder");
        // Q625's item path sets `NoRootFolder` for the folder neither lookup
        // found; Q626's folder give sets `NoRecipientRoot` for the 1546-1553
        // read that places the folder copy. A folder give never resolves an
        // item's folder (the give passes `recipientFolderId`), so the two never
        // collide and either refusal answers null here.
        if (c.NoRootFolder || c.NoRecipientRoot) return null;
        return new InventoryFolderBase(RootFolder, "root", principal, UUID.Zero);
    }

    /// <summary>
    /// Q626 <c>GetFolder</c> (Scene.Inventory.cs 1474, 1529): the module reads
    /// the sender's folders only. A case whose folder is missing answers null,
    /// which the connector folds a refusal and a transport failure into
    /// (XInventoryServicesConnector.cs 630-650), so the give reads it as the
    /// module's "Can't find folder to give" refusal (202-206).
    /// </summary>
    static InventoryFolderBase GetFolderCall(Rig rig, Case c, UUID principal, UUID id)
    {
        rig.Calls.Add("getFolder");
        if (c.MissingFolder) return null;
        return rig.SenderFolders.TryGetValue(id, out var folder) ? folder : null;
    }

    /// <summary>
    /// Q626 <c>GetFolderContent</c> (Scene.Inventory.cs 1505, 1562; the walk's
    /// 2738): the sender's tree for the give, the recipient's copies for the
    /// walk. The pin mutates the collection it is handed — 1582 sets
    /// <c>Items</c> to null and the walk removes items as it sends — so every
    /// read hands back a fresh copy and the store is never corrupted. A folder
    /// the store does not have answers an empty collection, as the connector's
    /// caught failure does (233-238).
    /// </summary>
    static InventoryCollection FolderContentCall(Rig rig, Case c, UUID principal, UUID id)
    {
        rig.Calls.Add("getFolderContent");
        Dictionary<UUID, FolderStore> source =
            principal == Sender ? rig.SenderContent : rig.RecipientContent;
        FolderStore store = source.TryGetValue(id, out var found) ? found : new FolderStore();
        return new InventoryCollection
        {
            Items = new List<InventoryItemBase>(store.Items),
            Folders = new List<InventoryFolderBase>(store.Folders),
            OwnerID = principal,
            FolderID = id,
        };
    }

    /// <summary>
    /// Q626 <c>AddFolder</c> (Scene.Inventory.cs 1502, 1560): the pin discards
    /// the answer, so a refusal is no stop and this is always true. The random
    /// id the scene drew (1557) becomes a sentinel and the copy is seated under
    /// its parent in the recipient's content, so the walk reads it back.
    /// </summary>
    static bool AddFolderCall(Rig rig, Case c, InventoryFolderBase folder)
    {
        rig.Calls.Add("addFolder");
        folder.ID = FolderSentinel(rig.FolderSeq++);
        rig.Folders.Add(folder);
        Store(rig.RecipientContent, folder.ParentID).Folders.Add(folder);
        return true;
    }

    static FolderStore Store(Dictionary<UUID, FolderStore> store, UUID folder)
    {
        if (!store.TryGetValue(folder, out var contents))
            store[folder] = contents = new FolderStore();
        return contents;
    }

    /// <summary>One item of the sender's folder tree, transferable unless the case refuses it.</summary>
    static InventoryItemBase FolderItem(UUID id, UUID folder, string name, bool noTransfer) => new(id, Sender)
    {
        AssetID = FolderAsset,
        AssetType = (int)AssetType.Object,
        InvType = (int)InventoryType.Object,
        Folder = folder,
        Name = name,
        Description = "a folder item",
        CurrentPermissions = noTransfer ? FullPerm & ~(uint)Mask.Transfer : FullPerm,
        BasePermissions = FullPerm,
        NextPermissions = (uint)(Mask.Move | Mask.Transfer),
        EveryOnePermissions = 0,
        GroupPermissions = 0,
        Flags = 0,
        SaleType = 0,
        SalePrice = 0,
        CreatorId = Creator.ToString(),
        CreationDate = FixedDate,
        GroupID = UUID.Zero,
        GroupOwned = false,
    };

    /// <summary>
    /// Q626: one folder copy the scene stored, as the walk's block generator
    /// and the Rust replay read it — the four fields
    /// <c>GenerateBulkUpdateFolderDataBlock</c> carries plus the version the
    /// copy was made with (1559).
    /// </summary>
    static object DescribeFolder(InventoryFolderBase folder) => new
    {
        id = folder.ID.ToString(),
        parent = folder.ParentID.ToString(),
        type = (int)folder.Type,
        name = folder.Name,
        version = (int)folder.Version,
    };

    /// <summary>
    /// Q626: one item copy the scene stored, under the names
    /// <c>GenerateBulkUpdateItemDataBlock</c> (2804-2841) and the Rust
    /// <c>PushItem</c> carry it, so the replay rebuilds the walk's tree from
    /// this rather than a read-back of the packet. The creator id is the pin's
    /// <c>CreatorIdAsUuid</c>, which the block writes and the walk's CRC sums.
    /// </summary>
    static object DescribeFolderItem(InventoryItemBase item) => new
    {
        item_id = item.ID.ToString(),
        asset_id = item.AssetID.ToString(),
        creator_id = item.CreatorIdAsUuid.ToString(),
        folder = item.Folder.ToString(),
        owner = item.Owner.ToString(),
        group_id = item.GroupID.ToString(),
        group_owned = item.GroupOwned,
        name = item.Name,
        description = item.Description,
        inv_type = item.InvType,
        asset_type = item.AssetType,
        sale_type = (int)item.SaleType,
        sale_price = item.SalePrice,
        base_mask = item.BasePermissions,
        owner_mask = item.CurrentPermissions,
        everyone_mask = item.EveryOnePermissions,
        next_mask = item.NextPermissions,
        group_mask = item.GroupPermissions,
        flags = item.Flags,
        creation_date = item.CreationDate,
    };

    /// <summary>
    /// The rig's `IMessageTransferModule`. Q666: the fake answers the
    /// off-region branch's callback (265-269) with the case's own flag, because
    /// the real module answers `false` through `HandleUndeliverableMessage`
    /// (`MessageTransferModule.cs` 185-205) when nothing can take the message
    /// and that answer is what makes the giver's alert at 268 reachable. Every
    /// case before Q666 took the flag's default and the fake answered `true`,
    /// so the alert had never been recorded.
    /// </summary>
    static object Transfer(Rig rig, GridInstantMessage im, MessageResultNotification result)
    {
        rig.Calls.Add("transferSend");
        rig.Transferred.Add(im);
        result(!rig.TransferFails);
        return null;
    }

    static object BulkUpdate(Rig rig, InventoryNodeBase node, UUID agent, object[] args)
    {
        rig.Calls.Add("bulkUpdate");
        if (node is InventoryItemBase item)
        {
            rig.BulkUpdates.Add(item);
            // LLClientView.SendBulkUpdateInventoryItem (2855-2859) hands the
            // item to the event queue with the viewer's own agent id and no
            // transaction id, which the queue then replaces with a random one.
            // Q912's update rows answer `RecordElements` false and stop here, for
            // the reason `Rig.RecordElements` records.
            if (!rig.RecordElements) return null;
            rig.Events.SendBulkUpdateInventoryItem(item, agent, null);
            while (rig.Queue.Count > 0)
            {
                var raw = rig.Queue.Dequeue();
                rig.Elements.Add(Placehold(rig, raw));
                ObserveElementCrc(raw, item);
            }
        }
        else if (node is InventoryFolderBase folder)
        {
            rig.Calls.Add("bulkUpdateFolder");
            // Q626: the pin walks the copies (LLClientView.SendBulkUpdateInventoryFolder
            // 2693-2776). The rig transcribes that walk with the pinned
            // serializer (PacketWalk), over the recipient's stored copies and a
            // fixed transaction — the pin draws UUID.Random() when the module
            // passes none (2696), so the recorded packets are the same on every
            // run. An absent recipient never reaches here (211-214), leaving
            // `BulkFolder` null.
            //
            // Q665: a decline or a task accept's folder branch passes the
            // folder's own id as the transaction (384, 339), so `a[1]` carries
            // it and the walk uses it rather than the drawn sentinel; the
            // offer's one-argument call leaves it null.
            UUID? transaction = args.Length > 1 && args[1] != null ? (UUID)args[1] : null;
            rig.BulkTransaction = transaction;
            rig.BulkFolder = PacketWalk.Walk(agent, transaction ?? WalkTransaction, folder, rig.Inventory);
        }
        return null;
    }

    /// <summary>
    /// Q912: <c>Scene.ChangePlacement</c>'s 682 call, the array overload of
    /// <c>SendBulkUpdateInventory</c> (13618-13700) that the single-node form at
    /// 2843 does not cover.
    ///
    /// In a case without a writer — every case but the three that walk 661's
    /// fallback — only the call is recorded, and the reasons are that its bytes
    /// cannot be. The rig's viewer is an `IClientAPI` proxy, so 13618 never runs and
    /// anything recorded from it would be a transcription written here rather than
    /// the pin's own output — a weaker claim than the give's and the moves'
    /// elements, where the rig hands a real `EventQueueGetModule` the real item and
    /// the bytes in `rig.Elements` are that method's. Three more things stand in the
    /// way, each on its own enough. The rig registers no `IEventQueue` on the scene
    /// at all, so 13620's `RequestModuleInterface` has nothing to answer and
    /// 13622-13626 would return before writing. The element's random values — the
    /// transaction 13632 draws, the item id 1756 drew, the CRC 13685 computes and
    /// the creation date 1841 stamps — are exactly what `Placehold` replaces, so
    /// what would survive is the field order and the empty `FolderData` array, and
    /// the field order is this file's reading of 13618-13700 restated as evidence.
    /// And 13685-13692's CRC is a third mask set, `PermissionMask.All` where the
    /// give's is `BulkFullMask`; putting it through `ObserveElementCrc` would add a
    /// mismatch that is not one and leave `crc.element.matched` below `elements`,
    /// which is the whole of what that block witnesses. Q941 closes the other half
    /// of that sentence — "leaving it out would record a CRC no block pins" — with
    /// `ObservePlacementCrc` at the writer boundary, which recomputes the same
    /// element at `PermissionMask.All` and counts it into `crc.placementElement`.
    ///
    /// Q941: in a case that has a writer the call forwards to the pin's own 13618
    /// first — `WriterHarness` — the queue the rig built is registered on the case's
    /// scene, and the bytes the writers enqueue are drained through `Placehold` and
    /// recorded as `placementBodies`: the pin's own output, its `<string />` for an
    /// empty description at 13683 included. The same goes for
    /// `SendRemoveInventoryItems` — 681's own target, 13561-13586 — whose element
    /// now carries 13574's `SessionID` as the harness's own named constant and
    /// stands in the recording as it stands. What keeps the bytes out of
    /// `ObserveElementCrc` is still the mask: 13685-13692's CRC is
    /// `PermissionMask.All` where that check recomputes over `BulkFullMask`, and a
    /// mismatch that is not one would stale what the `crc` block witnesses.
    /// </summary>
    static object BulkUpdateArrays(Rig rig)
    {
        rig.Calls.Add("bulkUpdateArrays");
        return null;
    }

    /// <summary>
    /// Q665: the item branch of a decline or a task accept hands the moved item
    /// to <c>SendInventoryItemCreateUpdate</c> (371, 325). The rig intercepts
    /// the call at the viewer boundary, as it does <c>SendInstantMessage</c>,
    /// and records the item's fields — the folder the move put it in among
    /// them — which the Rust replay rebuilds a
    /// <c>create_update_packet</c> from; the packet's own encoding and CRC are
    /// pinned by Q213's take oracle and the protocol fixtures, not here.
    /// </summary>
    static object CreateUpdate(Rig rig, InventoryItemBase item, uint callbackId)
    {
        rig.Calls.Add("createUpdate");
        rig.CreateUpdates.Add(item);
        rig.CallbackIds.Add(callbackId);
        return null;
    }

    static object RecipientMessage(Rig rig, GridInstantMessage im)
    {
        rig.Calls.Add("recipientMessage");
        rig.RecipientMessages.Add(im);
        return null;
    }

    /// <summary>
    /// Q941: the reflective pair <see cref="WriterHarness"/> writes and reads
    /// through, the dwell oracle's own. The walk is over the type and its bases,
    /// fields before properties, so a name that resolves nowhere throws at the set
    /// instead of leaving a zero in the object the pin then reads.
    /// </summary>
    static void SetMember(object target, string name, object value)
    {
        for (Type cursor = target.GetType(); cursor != null; cursor = cursor.BaseType)
        {
            FieldInfo field = cursor.GetField(name, BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic);
            if (field != null)
            {
                field.SetValue(target, value);
                return;
            }
            PropertyInfo property =
                cursor.GetProperty(name, BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic);
            if (property != null && property.CanWrite)
            {
                property.SetValue(target, value);
                return;
            }
        }

        throw new InvalidOperationException(name + " was not found on " + target.GetType());
    }

    /// <summary>Q941: the read-back half of <see cref="SetMember"/>.</summary>
    static object GetMember(object target, string name)
    {
        for (Type cursor = target.GetType(); cursor != null; cursor = cursor.BaseType)
        {
            FieldInfo field = cursor.GetField(name, BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic);
            if (field != null)
                return field.GetValue(target);
            PropertyInfo property =
                cursor.GetProperty(name, BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic);
            if (property != null)
                return property.GetValue(target);
        }

        throw new InvalidOperationException(name + " was not found on " + target.GetType());
    }

    /// <summary>
    /// Q941: one case's real client writer.
    ///
    /// `Scene.ChangePlacement`'s 679 reads `GetScenePresence(item.Owner)` and hands
    /// its `ControllingClient` to 681, 682 and 686. The rig's stand-in for that
    /// client is an `IClientAPI` proxy, so before this the three messages were
    /// recorded as call strings written here rather than as the pin's own output,
    /// and `BulkUpdateArrays`' own doc records why the bytes could not be: the rig
    /// registered no `IEventQueue`, so 13563-13568 and 13620-13626 would have
    /// returned before writing. This is the pin's own `LLClientView`, uninitialized
    /// over a bound loopback socket exactly as the dwell oracle's harness is, so
    /// all three methods run and 13586 and 13699 really do enqueue.
    ///
    /// Only the two fallback cases build one — the link's and the copy's
    /// `RefuseFirstAdd` case, one apiece — and only those register the queue on
    /// their scene. Every other case records the same three call strings through
    /// the proxy, and a queue appearing under a recording that does not ask for
    /// it would be a change to a dozen recordings to serve two.
    ///
    /// What the elements are worth is now the bytes as well as the run: the two
    /// observers drain the queue through `Placehold` after the method they observe
    /// and record the text as `placementBodies`, so what the replay compares
    /// against is the pin's own field order, its `<string />` for an empty
    /// description at 13683 and its `<uuid>` and `<binary>` forms. The four values
    /// that differ between runs — 1756's item id, 13632's transaction, 13685's CRC
    /// computed over them and the date the core stamps — are exactly what
    /// `Placehold` replaces, and the `SessionID` 13574 writes beside the agent id
    /// is this harness's own constant, named by the cases that build one and
    /// carried in the recording as it stands. The bytes stay out of
    /// `ObserveElementCrc` for the reason `BulkUpdateArrays` gives — the CRC at
    /// 13685-13692 is `PermissionMask.All` where that check recomputes over
    /// `BulkFullMask` — and go through `ObservePlacementCrc` instead, which is
    /// what pins the third mask set against an element this harness made the pin
    /// write rather than against a sum this file computes.
    /// </summary>
    sealed class WriterHarness : IDisposable
    {
        public LLClientView View { get; }
        readonly UdpClient Listener;
        readonly Socket ServerSocket;

        public WriterHarness(Scene scene, UUID agent, UUID session)
        {
            Listener = new UdpClient(new IPEndPoint(IPAddress.Loopback, 0));
            IPEndPoint remote = (IPEndPoint)Listener.Client.LocalEndPoint;
            ServerSocket = new Socket(AddressFamily.InterNetwork, SocketType.Dgram, ProtocolType.Udp);
            ServerSocket.Bind(new IPEndPoint(IPAddress.Loopback, 0));
            LLUDPServer server = (LLUDPServer)RuntimeHelpers.GetUninitializedObject(typeof(LLUDPServer));
            SetMember(server, "m_udpSocket", ServerSocket);
            ThrottleRates rates = new(new IniConfigSource(new StringReader("")));
            // Qualified because `OpenMetaverse` declares a `TokenBucket` of its own
            // and both namespaces are in scope here; the one `LLUDPClient` takes is
            // the client stack's.
            OpenSim.Region.ClientStack.LindenUDP.TokenBucket parent =
                new(null, rates.Total, rates.Total);
            LLUDPClient client = new(server, rates, parent, 1, agent, remote, 0, 0);
            if (!client.IsConnected)
                throw new InvalidOperationException("the client is not connected");
            View = (LLClientView)RuntimeHelpers.GetUninitializedObject(typeof(LLClientView));
            SetMember(View, "m_udpServer", server);
            SetMember(View, "m_udpClient", client);
            SetMember(View, "m_agentId", agent);
            SetMember(View, "m_sessionId", session);
            // 676-679's scene and the two ids 13574 writes. Every member is read
            // back through the same walk `SetMember` writes through, so a name that
            // resolves somewhere the write did not land throws here instead of
            // putting a zero into a recording.
            SetMember(View, "m_scene", scene);
            if (!ReferenceEquals(GetMember(View, "m_udpServer"), server))
                throw new InvalidOperationException("m_udpServer was not set");
            if (!ReferenceEquals(GetMember(View, "m_udpClient"), client))
                throw new InvalidOperationException("m_udpClient was not set");
            if (!ReferenceEquals(GetMember(View, "m_scene"), scene))
                throw new InvalidOperationException("m_scene was not set");
            if (!agent.Equals(GetMember(View, "m_agentId")))
                throw new InvalidOperationException("m_agentId was not set");
            if (!session.Equals(GetMember(View, "m_sessionId")))
                throw new InvalidOperationException("m_sessionId was not set");
        }

        public void Dispose()
        {
            Listener.Close();
            ServerSocket.Close();
        }
    }

    /// <summary>
    /// One queue for the recipient, so the pin's own <c>Enqueue</c> stores the
    /// element instead of logging that the agent has no queue.
    /// </summary>
    static Queue<byte[]> NewQueue(Rig rig)
    {
        var field = typeof(EventQueueGetModule).GetField("queues", BindingFlags.Instance | BindingFlags.NonPublic);
        var queues = (System.Collections.IDictionary)field.GetValue(rig.Events);
        var queue = new Queue<byte[]>();
        queues[Recipient] = queue;
        queues[Sender] = queue;
        return queue;
    }

    /// <summary>
    /// A real presence for the recipient, through the scene graph's own
    /// creation method, so <c>scene.GetScenePresence</c> answers it.
    /// </summary>
    static void AddPresence(Scene scene, IClientAPI client)
    {
        var graphField = typeof(Scene).GetField("m_sceneGraph", BindingFlags.Instance | BindingFlags.NonPublic);
        var graph = graphField.GetValue(scene);
        var method = graph.GetType().GetMethod(
            "CreateAndAddChildScenePresence",
            BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public);
        if (method is null) throw new InvalidOperationException("the scene graph has no presence creation");
        var presence = method.Invoke(graph, [client, new AvatarAppearance(), PresenceType.User]);
        if (presence is null) throw new InvalidOperationException("the scene graph made no presence");
        // Nothing is added to `rig.Calls` here. This runs during the case's
        // setup, before `new InventoryTransferModule()` at 364, so an entry
        // would be the rig's own scaffolding and would sit ahead of every call
        // the module makes: a reader could not tell the module's order from the
        // rig's. The case records `present` instead, and the module's own
        // `scene.GetScenePresence` (167) is what the installed presence answers.
    }

    static void Invoke(object target, string method, params object[] args)
    {
        var found = target.GetType().GetMethod(method, BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public);
        if (found is null) throw new InvalidOperationException($"no method {method}");
        found.Invoke(target, args);
    }

    static object Note(List<string> list, List<string> calls, string call, string text)
    {
        calls.Add(call);
        list.Add(text);
        return null;
    }

    /// <summary>
    /// The three values <c>UUID.Random()</c> chose, replaced so two runs record
    /// the same text: the copy id, the bulk update's transaction id and the
    /// CRC computed over that id.
    /// </summary>
    static string Placehold(Rig rig, byte[] bytes)
    {
        string text = Encoding.UTF8.GetString(bytes);
        foreach (var item in rig.Added)
            text = text.Replace(item.ID.ToString(), "«id»");
        text = Regex.Replace(text, "(<key>TransactionID</key><uuid>)[0-9a-fA-F-]{36}(</uuid>)", "$1«transaction»$2");
        // The CRC is computed over the copy id, and the creation date is the
        // second the item was built, so neither survives a second run.
        text = Regex.Replace(text, "(<key>CRC</key><binary>)[^<]*(</binary>)", "$1«crc»$2");
        text = Regex.Replace(text, "(<key>CRC</key><integer>)[0-9]+(</integer>)", "$1«crc»$2");
        text = Regex.Replace(text, "(<key>CreationDate</key><integer>)[0-9]+(</integer>)", "$1«date»$2");
        return text;
    }

    static object DescribeItem(Rig rig, InventoryItemBase item) => new
    {
        idGenerated = item.ID != SourceItem && item.ID.Guid.Version == 4,
        assetId = item.AssetID.ToString(),
        folder = item.Folder.ToString(),
        owner = item.Owner.ToString(),
        name = item.Name,
        description = item.Description,
        assetType = item.AssetType,
        invType = item.InvType,
        creatorId = item.CreatorId,
        creatorData = item.CreatorData,
        currentPermissions = item.CurrentPermissions,
        basePermissions = item.BasePermissions,
        nextPermissions = item.NextPermissions,
        everyOnePermissions = item.EveryOnePermissions,
        groupPermissions = item.GroupPermissions,
        flags = item.Flags,
        groupId = item.GroupID.ToString(),
        groupOwned = item.GroupOwned,
        saleType = (int)item.SaleType,
        salePrice = item.SalePrice,
        // InventoryItemBase stamps its own creation date, so the copy does
        // not carry the source's; two runs differ by the second they ran in.
        creationDateIsNow = Math.Abs(item.CreationDate - Now) <= 5,
        creationDateFromSource = item.CreationDate == FixedDate,
        experienceId = item.ExperienceID.ToString(),
    };

    static object DescribeMessage(Rig rig, GridInstantMessage im)
    {
        string bucket = im.binaryBucket is null ? "" : Convert.ToHexString(im.binaryBucket);
        string session = new UUID(im.imSessionID).ToString();
        foreach (var item in rig.Added)
        {
            session = session.Replace(item.ID.ToString(), "«id»");
            bucket = bucket.Replace(
                item.ID.ToString().Replace("-", "").ToUpperInvariant(), "«id-hex»");
        }
        return new
        {
            fromAgentId = new UUID(im.fromAgentID).ToString(),
            fromAgentName = im.fromAgentName,
            toAgentId = new UUID(im.toAgentID).ToString(),
            dialog = (int)im.dialog,
            fromGroup = im.fromGroup,
            message = im.message,
            sessionId = session,
            offline = (int)im.offline,
            position = new[] { im.Position.X, im.Position.Y, im.Position.Z },
            binaryBucket = bucket,
            bucketLength = im.binaryBucket?.Length ?? 0,
            parentEstateId = im.ParentEstateID,
            regionId = new UUID(im.RegionID).ToString(),
            timestampSet = im.timestamp != 0,
        };
    }

    // -----------------------------------------------------------------------
    // Q665 (P5.34): the accept and decline arms
    // -----------------------------------------------------------------------

    /// <summary>
    /// Q665: one accept or decline, run through the pinned module's three other
    /// arms (274-401). The acceptor is the Recipient — the client the module
    /// sees, whose inventory holds the copy — and the message is addressed to
    /// the Sender, the offer's giver and the forward's address. The copy is
    /// seeded before the run, as the offer's give left it: an item in
    /// `ObjectFolder`, or a folder under it with nothing inside, so the folder
    /// branch's walk is the one packet its root block makes.
    ///
    /// The rig is the offer's, with the response's own inventory fake: the
    /// trash read, the copy read, the destination read, the two moves and the
    /// walk's content reads. The viewer is the offer's, recording the forward
    /// (`SendInstantMessage` to the giver), the create-update
    /// (`SendInventoryItemCreateUpdate`) and the folder walk
    /// (`SendBulkUpdateInventory(folder, folder.ID)`).
    /// </summary>
    static object ObserveResponse(ResponseCase c)
    {
        var config = new IniConfigSource();
        var info = new RegionInfo { RegionName = "Fixture" };
        info.RegionSettings.RegionUUID = RegionId;
        info.EstateSettings.ParentEstateID = EstateId;
        var scene = new FixtureScene(info, config);

        var rig = new Rig { Scene = scene };

        bool isTaskAccept = c.Dialog == (byte)InstantMessageDialog.TaskInventoryAccepted;
        // The destination the move puts the copy under: the Trash folder for a
        // decline (348), the bucket's folder for a task accept (300). An accept
        // moves nothing, so its destination is unused.
        UUID destination = isTaskAccept ? DestFolder : TrashFolder;
        // The copy's owner: the acceptor, or someone else for the
        // `CopyOwnedByOther` cases, whose move's principal — `item.Owner`
        // (370, 324) or `folder.Owner` (371) — reads back as the copy's own.
        UUID owner = c.CopyOwnedByOther ? Other : Recipient;
        // The copy's folder before the move, or the destination when the case
        // puts it there already (364, 318's test).
        UUID copyFolder = c.AlreadyInPlace ? destination : ObjectFolder;

        var items = new Dictionary<UUID, InventoryItemBase>();
        var folders = new Dictionary<UUID, InventoryFolderBase>();
        var contents = new Dictionary<UUID, FolderStore>();
        if (!c.MissingCopy)
        {
            if (c.CopyIsFolder)
            {
                folders[Copy] = new InventoryFolderBase(
                    Copy, "Copy Folder", owner, (short)FolderType.Object, copyFolder, 1);
                // Empty content: the walk is the one packet its root block makes.
                contents[Copy] = new FolderStore();
            }
            else
            {
                items[Copy] = new InventoryItemBase(Copy, owner)
                {
                    AssetID = SourceAsset,
                    AssetType = (int)AssetType.Object,
                    InvType = (int)InventoryType.Object,
                    Folder = copyFolder,
                    Name = "Copy",
                    Description = "a description",
                    CurrentPermissions = FullPerm,
                    BasePermissions = FullPerm,
                    NextPermissions = (uint)(Mask.Move | Mask.Transfer),
                    EveryOnePermissions = 0,
                    GroupPermissions = 0,
                    Flags = 0,
                    SaleType = 0,
                    SalePrice = 0,
                    CreatorId = Creator.ToString(),
                    CreationDate = FixedDate,
                    GroupID = UUID.Zero,
                    GroupOwned = false,
                };
            }
        }
        // The task accept's destination folder, when it is there to be found.
        if (isTaskAccept && !c.MissingDestination)
        {
            folders[DestFolder] = new InventoryFolderBase(
                DestFolder, "Destination", Recipient, (short)FolderType.Object, RootFolder, 1);
        }

        var inventoryService = InputProxy.For<IInventoryService>((m, a) => m switch
        {
            "GetFolderForType" => ResponseFolderForType(rig, c, (FolderType)a[1]),
            "GetItem" => ResponseGetItem(rig, items, (UUID)a[1]),
            "GetFolder" => ResponseGetFolder(rig, folders, (UUID)a[1]),
            "GetFolderContent" => ResponseFolderContent(rig, (UUID)a[0], contents, (UUID)a[1]),
            "MoveItems" => ResponseMoveItems(rig, (UUID)a[0], (List<InventoryItemBase>)a[1]),
            "MoveFolder" => ResponseMoveFolder(rig, (InventoryFolderBase)a[0]),
            _ => Unexpected(rig, m),
        });
        rig.Inventory = inventoryService;
        scene.RegisterModuleInterface<IInventoryService>(inventoryService);
        scene.RegisterModuleInterface<IUserAccountService>(InputProxy.For<IUserAccountService>((m, a) => m switch
        {
            "GetUserAccount" => null,
            _ => Unexpected(rig, m),
        }));
        scene.RegisterModuleInterface<IMessageTransferModule>(InputProxy.For<IMessageTransferModule>((m, a) => m switch
        {
            "SendInstantMessage" => Transfer(rig, (GridInstantMessage)a[0], (MessageResultNotification)a[1]),
            _ => Unexpected(rig, m),
        }));
        rig.Events = new EventQueueGetModule();
        rig.Queue = NewQueue(rig);

        // The giver is a presence only when the case says so; the forward's
        // `scene.GetScenePresence(new UUID(im.toAgentID))` (280, 388) answers
        // it, and an absent giver takes the module's off-region branch.
        if (c.GiverPresent)
        {
            AddPresence(scene, Client(rig, Sender, "Fixture Giver", "Fixture"));
        }
        var acceptor = Client(rig, Recipient, "Fixture Acceptor", "Fixture");

        var module = new InventoryTransferModule();
        module.Initialise(config);
        module.AddRegion(scene);
        module.RegionLoaded(scene);
        // The acceptor's client is the one the module is subscribed to (125-129):
        // it is the client whose `AgentId` the arms read as `agentID`.
        Invoke(module, "OnNewClient", acceptor);
        if (rig.InstantMessage is null)
            throw new InvalidOperationException("the module did not subscribe OnInstantMessage");

        var im = new GridInstantMessage(
            scene, Recipient, "Fixture Acceptor", Sender,
            c.Dialog, false, "here", c.ZeroSession ? UUID.Zero : Copy,
            false, Position, ResponseBucket(c, isTaskAccept), true);
        rig.InstantMessage.DynamicInvoke(acceptor, im);

        return new
        {
            calls = rig.Calls.ToArray(),
            agentAlerts = rig.AgentAlerts.ToArray(),
            moved = rig.Moved.ToArray(),
            // The item the item branch hands `SendInventoryItemCreateUpdate`,
            // under the names `GenerateBulkUpdateItemDataBlock` carries, so the
            // replay rebuilds a `CreateUpdateItem` from it.
            createUpdates = rig.CreateUpdates.Select(i => DescribeFolderItem(i)).ToArray(),
            callbackIds = rig.CallbackIds.ToArray(),
            // The folder branch's walk transaction: the folder's own id
            // (384, 339), or null when no walk ran.
            bulkTransaction = rig.BulkTransaction?.ToString(),
            bulkFolder = rig.BulkFolder,
            forwarded = rig.RecipientMessages.Select(m => DescribeMessage(rig, m)).ToArray(),
            transferred = rig.Transferred.Select(m => DescribeMessage(rig, m)).ToArray(),
        };
    }

    /// <summary>
    /// The task accept's bucket: the destination folder id at offset 0 (300),
    /// sixteen zero bytes for the zero-destination return (300-301), two bytes
    /// for the short-bucket return (296-297), and — for the dialogs that do not
    /// read it — the three bytes a decline or an accept forwards unchanged.
    /// </summary>
    static byte[] ResponseBucket(ResponseCase c, bool isTaskAccept)
    {
        if (!isTaskAccept) return PlainBucket;
        if (c.ShortBucket) return [0x06, 0xAA];
        if (c.ZeroDestination) return new byte[16];
        var bucket = new byte[16];
        DestFolder.ToBytes(bucket, 0);
        return bucket;
    }

    /// <summary>
    /// `GetFolderForType(agentID, FolderType.Trash)` (348): the Trash folder,
    /// or null when the case withholds it — the alert (351) the arm returns on.
    /// </summary>
    static InventoryFolderBase ResponseFolderForType(Rig rig, ResponseCase c, FolderType type)
    {
        rig.Calls.Add($"folderForType:{(int)type}");
        if (c.MissingTrash) return null;
        return new InventoryFolderBase(TrashFolder, "trash", Recipient, (short)FolderType.Trash, UUID.Zero, 1);
    }

    static InventoryItemBase ResponseGetItem(Rig rig, Dictionary<UUID, InventoryItemBase> items, UUID id)
    {
        rig.Calls.Add("getItem");
        return items.TryGetValue(id, out var item) ? item : null;
    }

    /// <summary>
    /// `GetFolder` (306 for the task accept's destination, 331/377 for the copy
    /// when it is a folder): a folder the case seeded, or null.
    /// </summary>
    static InventoryFolderBase ResponseGetFolder(Rig rig, Dictionary<UUID, InventoryFolderBase> folders, UUID id)
    {
        rig.Calls.Add("getFolder");
        return folders.TryGetValue(id, out var folder) ? folder : null;
    }

    /// <summary>
    /// `GetFolderContent` behind the folder branch's walk (2738): the copy's
    /// empty content, so the walk is the one packet its root block makes.
    /// </summary>
    static InventoryCollection ResponseFolderContent(
        Rig rig, UUID principal, Dictionary<UUID, FolderStore> contents, UUID id)
    {
        rig.Calls.Add("getFolderContent");
        FolderStore store = contents.TryGetValue(id, out var found) ? found : new FolderStore();
        return new InventoryCollection
        {
            Items = new List<InventoryItemBase>(store.Items),
            Folders = new List<InventoryFolderBase>(store.Folders),
            OwnerID = principal,
            FolderID = id,
        };
    }

    /// <summary>
    /// `MoveItems(item.Owner, [item])` (370, 324): the principal is the item's
    /// own owner and the item already carries the folder the arm assigned. The
    /// pin discards the answer, so this is always true.
    /// </summary>
    static bool ResponseMoveItems(Rig rig, UUID principal, List<InventoryItemBase> moves)
    {
        foreach (var item in moves)
        {
            rig.Calls.Add("moveItems");
            rig.Moved.Add($"moveItems:{principal}:{item.ID}:{item.Folder}");
        }
        return true;
    }

    /// <summary>
    /// `MoveFolder(folder)` (371, 337): the principal is the folder's own owner
    /// and the folder already carries the new parent. The pin discards the
    /// answer, so this is always true.
    /// </summary>
    static bool ResponseMoveFolder(Rig rig, InventoryFolderBase folder)
    {
        rig.Calls.Add("moveFolder");
        rig.Moved.Add($"moveFolder:{folder.ID}:{folder.ParentID}:{folder.Owner}");
        return true;
    }

    static object Unexpected(Rig rig, string method)
    {
        rig.Calls.Add("unexpected:" + method);
        throw new InvalidOperationException("unexpected fixture input: " + method);
    }

    /// <summary>The enum values the row's constants come from, read from the pin.</summary>
    static object Enums() => new
    {
        dialog = new
        {
            inventoryOffered = (byte)InstantMessageDialog.InventoryOffered,
            inventoryAccepted = (byte)InstantMessageDialog.InventoryAccepted,
            inventoryDeclined = (byte)InstantMessageDialog.InventoryDeclined,
            taskInventoryOffered = (byte)InstantMessageDialog.TaskInventoryOffered,
            // Q665 (P5.34): the task arms' two dialogs, which the offer's
            // recording did not name.
            taskInventoryAccepted = (byte)InstantMessageDialog.TaskInventoryAccepted,
            taskInventoryDeclined = (byte)InstantMessageDialog.TaskInventoryDeclined,
            messageFromAgent = (byte)InstantMessageDialog.MessageFromAgent,
            messageFromObject = (byte)InstantMessageDialog.MessageFromObject,
        },
        assetType = Named<AssetType>(),
        folderType = Named<FolderType>(),
        inventoryType = Named<InventoryType>(),
        permissionMask = Named<Mask>(),
        inventoryItemFlags = Named<InventoryItemFlags>(),
        // What each enum is declared over, and the assembly that declares it.
        // The recorded values cannot answer that: a negative member rules out an
        // unsigned type but not `sbyte` against `short` against `int`, and
        // `plan_offer` narrows the bucket's byte with `as i8` because
        // `InventoryTransferModule.cs` 163 casts it to `AssetType`.
        underlying = new
        {
            dialog = Underlying<InstantMessageDialog>(),
            assetType = Underlying<AssetType>(),
            folderType = Underlying<FolderType>(),
            inventoryType = Underlying<InventoryType>(),
            permissionMask = Underlying<Mask>(),
            inventoryItemFlags = Underlying<InventoryItemFlags>(),
        },
    };

    /// <summary>
    /// <c>Enum.GetUnderlyingType</c> over <typeparamref name="T"/>, with the
    /// assembly and the version that declare it. <c>AssetType</c> is declared in
    /// <c>OpenMetaverse.Types</c> and not in <c>OpenMetaverse</c>, so a reader
    /// who looks in the wrong one of the two finds no enum at all.
    /// </summary>
    static object Underlying<T>() where T : struct, Enum
    {
        var type = typeof(T);
        var name = type.Assembly.GetName();
        return new
        {
            type = Enum.GetUnderlyingType(type).Name,
            assembly = name.Name,
            version = name.Version?.ToString(),
        };
    }

    static object Named<T>() where T : struct, Enum
    {
        var map = new Dictionary<string, string>();
        foreach (var name in Enum.GetNames<T>())
        {
            var value = Enum.Parse<T>(name);
            var number = System.Convert.ToInt64(System.Convert.ChangeType(value, Enum.GetUnderlyingType(typeof(T))));
            map[name] = number.ToString();
        }
        return map;
    }

    /// <summary>
    /// <c>Helpers.InventoryCRC</c> over a fixed item id, at each of the three
    /// mask sets the pin's call sites declare. The two bulk-update sites pass the
    /// same sixteen arguments in the same order — <c>EventQueueGetHandlers.cs</c>
    /// 505-512 and <c>LLClientView.cs</c> 2908-2915 — but the same-named
    /// <c>FULL_MASK_PERMISSIONS</c> is <c>(uint)0x7fffffff</c> (eight hex F)
    /// in <c>SendInventoryItemCreateUpdate</c>, <c>LLClientView.cs</c> 2869,
    /// and <c>(uint)0x7ffffff</c> (seven) in <c>SendBulkUpdateInventoryItem</c>,
    /// <c>EventQueueGetHandlers.cs</c> 468. The library adds all four to its
    /// running sum, so the two elements carry CRCs differing by
    /// <c>0x20000000</c> and the recording carries both: <c>value</c> is the
    /// create-update one and <c>bulk</c> the one the give element must carry.
    /// Q941 adds the third, <c>placement</c>: <c>PermissionMask.All</c>
    /// (<c>Util.cs</c> 86), which <c>Scene.ChangePlacement</c>'s 682 reaches
    /// through the two-array overload of <c>SendBulkUpdateInventory</c> and which
    /// <c>LLClientView.cs</c> 13685-13692 passes at all four permission
    /// arguments. Its element is recorded as <c>placementBodies</c> with the CRC
    /// stripped, so this block and <c>placementElement</c> are the only two places
    /// the fixture says what that mask is. The bytes are the encoder's own,
    /// big-endian as the masks above are.
    /// </summary>
    /// <summary>
    /// <c>FULL_MASK_PERMISSIONS</c> as <c>SendBulkUpdateInventoryItem</c> declares
    /// it (<c>EventQueueGetHandlers.cs</c> 468), seven hex F. Class-level because
    /// <c>ObserveElementCrc</c> below checks an element the pin wrote against it,
    /// and not only <c>Crc</c>'s own call.
    /// </summary>
    const uint BulkFullMask = 0x07ffffff;

    /// <summary>The three counters <c>ObserveElementCrc</c> accumulates while the
    /// cases run, and the block <c>Crc</c> writes them into. <c>Main</c> observes
    /// every case before it serialises, so they are complete by then.</summary>
    static int ElementCrcElements;
    static int ElementCrcMatched;
    static readonly List<string> ElementCrcMismatched = [];

    static object Crc()
    {
        const uint Full = 0x7fffffff;
        const uint BulkFull = BulkFullMask;
        static uint Sum(uint mask) => Helpers.InventoryCRC(
            1000, 0, (sbyte)InventoryType.Object, (sbyte)AssetType.Object, SourceAsset,
            UUID.Zero, 100, Recipient, Creator, FixedId, ObjectFolder,
            mask, 1, mask, mask, mask);
        uint value = Sum(Full);
        uint bulk = Sum(BulkFull);
        uint placement = Sum(PlacementAll);
        return new
        {
            value,
            bytes = Convert.ToHexString(CrcBytes.ToBigEndianBytes(value)),
            base64 = Convert.ToBase64String(CrcBytes.ToBigEndianBytes(value)),
            bulk = new
            {
                value = bulk,
                bytes = Convert.ToHexString(CrcBytes.ToBigEndianBytes(bulk)),
                base64 = Convert.ToBase64String(CrcBytes.ToBigEndianBytes(bulk)),
            },
            // Q941: the third mask set, `PermissionMask.All`, over the same
            // sixteen arguments. `Scene.ChangePlacement`'s 682 reaches the
            // two-array overload of `SendBulkUpdateInventory`, whose 13685-13692
            // passes it at all four permission arguments, and the element it
            // enqueues is recorded as `placementBodies` with its CRC stripped to
            // `«crc»` — so without this block no number in the fixture says what
            // that mask is. `placementElement` below is the observation of it in
            // an element the pin wrote.
            placement = new
            {
                value = placement,
                bytes = Convert.ToHexString(CrcBytes.ToBigEndianBytes(placement)),
                base64 = Convert.ToBase64String(CrcBytes.ToBigEndianBytes(placement)),
            },
            element = new
            {
                mask = $"0x{BulkFullMask:x8}",
                elements = ElementCrcElements,
                matched = ElementCrcMatched,
                mismatched = ElementCrcMismatched,
            },
            placementElement = new
            {
                mask = $"0x{PlacementAll:x8}",
                elements = PlacementCrcElements,
                matched = PlacementCrcMatched,
                mismatched = PlacementCrcMismatched,
            },
        };
    }

    /// <summary>
    /// The <c>CRC</c> the pin's own <c>EventQueueGetModule.SendBulkUpdateInventoryItem</c>
    /// wrote into the element, observed before <c>Placehold</c> strips it. The
    /// element in <c>rig.Elements</c> is that method's own output — the rig hands
    /// it a real <c>EventQueueGetModule</c> and a real <c>Queue&lt;byte[]&gt;</c> in
    /// its private <c>queues</c> field — and its <c>CRC</c> is the one field no
    /// recorded case carries, because it is computed over the copy id the run drew.
    /// Checking it here against <c>Helpers.InventoryCRC</c> over the item's own six
    /// ids at <c>BulkFullMask</c> is what ties <c>EventQueueGetHandlers.cs</c> 468's
    /// value to an element the pin actually wrote, and not only to a call this file
    /// makes: a call site passing the item's own masks, or a mask of eight hex F,
    /// would leave <c>matched</c> below <c>elements</c> and name the case.
    /// </summary>
    static void ObserveElementCrc(byte[] raw, InventoryItemBase item)
    {
        ElementCrcElements++;
        string text = Encoding.UTF8.GetString(raw);
        var match = Regex.Match(text, "<key>CRC</key><(binary|integer)>([^<]*)</\\1>");
        if (!match.Success)
        {
            ElementCrcMismatched.Add("the element carries no CRC");
            return;
        }
        uint written = match.Groups[1].Value == "binary"
            ? BigEndian(Convert.FromBase64String(match.Groups[2].Value))
            : uint.Parse(match.Groups[2].Value);
        uint expected = Helpers.InventoryCRC(
            1000, 0, (sbyte)item.InvType, (sbyte)item.AssetType, item.AssetID,
            item.GroupID, 100, item.Owner, item.CreatorIdAsUuid, item.ID, item.Folder,
            BulkFullMask, 1, BulkFullMask, BulkFullMask, BulkFullMask);
        if (written == expected)
        {
            ElementCrcMatched++;
        }
        else
        {
            ElementCrcMismatched.Add(
                $"{item.ID}: the pin wrote {written}, the bulk mask gives {expected}");
        }
    }

    /// <summary>
    /// Q941: the third mask set the fixture pins, and the one a placement
    /// element's <c>CRC</c> is built over. <c>Scene.ChangePlacement</c>'s 682
    /// reaches <c>LLClientView.SendBulkUpdateInventory</c>'s two-array overload,
    /// whose 13685-13692 passes <c>(uint)PermissionMask.All</c> at all four
    /// permission arguments — <c>Util.cs</c> 86, whose own comment at 84-85 is
    /// why this is not <c>AllAndExport</c> (<c>0x9e000</c>, 87). It is read off
    /// the pin's enum and not typed as a number, so what
    /// <c>crc.placement</c> records is the value the compiler sees for that
    /// member and not this file's reading of it: the two
    /// <c>FULL_MASK_PERMISSIONS</c> spellings Q625 found are the shape of error
    /// a typed literal hides.
    /// </summary>
    const uint PlacementAll = (uint)Mask.All;

    /// <summary>The three counters <c>ObservePlacementElementCrc</c> accumulates
    /// while the cases run, and the block <c>Crc</c> writes them into. <c>Main</c>
    /// observes every case before it serialises, so they are complete by then.</summary>
    static int PlacementCrcElements;
    static int PlacementCrcMatched;
    static readonly List<string> PlacementCrcMismatched = [];

    /// <summary>
    /// Observe the element(s) 13699 enqueued for one 682 call, against the items
    /// the writer was handed. 682 passes <c>[item]</c> — one element and one item,
    /// <c>Scene.Inventory.cs</c> 682 — so the pairing is positional and the count
    /// check below is what says so rather than an assumption this file makes.
    ///
    /// The bytes are taken off the queue and put straight back, in order, so the
    /// case's own drain still sees them and records the text as
    /// <c>placementBodies</c> exactly as before; nothing about the recording moves.
    /// What this adds is the one observation the recording cannot carry: the
    /// element's <c>CRC</c> is computed over the item id 1756 drew and the
    /// transaction 13632 drew, so <c>Placehold</c> strips it to <c>«crc»</c> and
    /// no case ever holds it. Checking it here against the mask 13685-13692 names
    /// is what ties that call site to an element the pin actually wrote, and not
    /// only to a sum this file computes: a writer passing the item's own masks,
    /// <c>AllAndExport</c> or the give's <c>BulkFullMask</c> would leave
    /// <c>matched</c> below <c>elements</c> and name the item in
    /// <c>mismatched</c>.
    /// </summary>
    static void ObservePlacementCrc(Rig rig, int before, InventoryItemBase[] placed)
    {
        // The whole queue comes off and goes back on, in order, because
        // `Queue<byte[]>` only offers the head: a window measured as a *count*
        // (`while (Count > before)`) would take the oldest elements and leave the
        // new one at the tail, which is 681's removal observed as though it were
        // 682's and the two recorded bodies swapped. Draining all of it and
        // re-enqueueing the same `byte[]` references leaves the queue exactly as
        // it was, so the case's own drain still records what it recorded before.
        var all = new List<byte[]>();
        while (rig.Queue.Count > 0) all.Add(rig.Queue.Dequeue());
        foreach (var raw in all) rig.Queue.Enqueue(raw);
        var added = all.Count - before;
        if (added < 0) added = 0;
        var fresh = all.GetRange(all.Count - added, added);
        if (fresh.Count != placed.Length)
        {
            PlacementCrcElements++;
            PlacementCrcMismatched.Add(
                $"the writer enqueued {fresh.Count} element(s) for {placed.Length} item(s)");
            return;
        }
        for (var i = 0; i < fresh.Count; i++)
        {
            ObservePlacementElementCrc(fresh[i], placed[i]);
        }
    }

    /// <summary>
    /// The <c>CRC</c> the pin's own <c>LLClientView.SendBulkUpdateInventory</c>
    /// (13618-13700) wrote into a placement element, observed before
    /// <c>Placehold</c> strips it. This is the placement twin of
    /// <c>ObserveElementCrc</c> above and differs from it in the mask alone:
    /// 13685-13692 masks with <c>PermissionMask.All</c> where
    /// <c>EventQueueGetHandlers.cs</c> 505-512 masks with <c>BulkFullMask</c>, and
    /// the same sixteen arguments go in beside it. Keeping the two apart is the
    /// point — folding a placement element into <c>ObserveElementCrc</c> would add
    /// a mismatch that is not one and leave <c>crc.element.matched</c> below
    /// <c>elements</c>, which is the whole of what that block witnesses.
    /// </summary>
    static void ObservePlacementElementCrc(byte[] raw, InventoryItemBase item)
    {
        PlacementCrcElements++;
        string text = Encoding.UTF8.GetString(raw);
        var match = Regex.Match(text, "<key>CRC</key><(binary|integer)>([^<]*)</\\1>");
        if (!match.Success)
        {
            PlacementCrcMismatched.Add($"{item.ID}: the element carries no CRC");
            return;
        }
        uint written = match.Groups[1].Value == "binary"
            ? BigEndian(Convert.FromBase64String(match.Groups[2].Value))
            : uint.Parse(match.Groups[2].Value);
        uint expected = Helpers.InventoryCRC(
            1000, 0, (sbyte)item.InvType, (sbyte)item.AssetType, item.AssetID,
            item.GroupID, 100, item.Owner, item.CreatorIdAsUuid, item.ID, item.Folder,
            PlacementAll, 1, PlacementAll, PlacementAll, PlacementAll);
        if (written == expected)
        {
            PlacementCrcMatched++;
        }
        else
        {
            PlacementCrcMismatched.Add(
                $"{item.ID}: the pin wrote {written}, PermissionMask.All gives {expected}");
        }
    }

    /// <summary>The four big-endian bytes the encoder writes a <c>uint</c> as.</summary>
    static uint BigEndian(byte[] bytes)
    {
        uint value = 0;
        foreach (byte b in bytes) value = (value << 8) | b;
        return value;
    }

    /// <summary>
    /// The two <c>UUID</c> byte conversions the bucket reads and writes, with
    /// fixed inputs: the copy id's bytes at offset 1, and the parse back.
    /// </summary>
    static object UuidBytes()
    {
        var bucket = new byte[17];
        bucket[0] = (byte)AssetType.Object;
        FixedId.ToBytes(bucket, 1);
        var round = new UUID(bucket, 1);
        var zero = new byte[17];
        UUID.Zero.ToBytes(zero, 1);
        return new
        {
            write = Convert.ToHexString(bucket),
            writeLength = bucket.Length,
            parse = round.ToString(),
            parseRoundTrip = round == FixedId,
            zeroWrite = Convert.ToHexString(zero),
            zeroParse = new UUID(zero, 1).ToString(),
        };
    }

    /// <summary><c>LLClientView.cs</c> 1206's destination for the sender name.</summary>
    const int NameMax = 255;

    /// <summary><c>LLClientView.cs</c> 1211's destination for the message.</summary>
    const int MessageMax = 1024;

    /// <summary>
    /// The two text fields the rewritten message carries, cut by the pin's own
    /// <c>Util.osUTF8Getbytes</c> at the parameters <c>LLClientView.cs</c> 1206
    /// and 1211 pass. Both call sites take the position overload (<c>Util.cs</c>
    /// 2974), which the plain overload at 2958 reaches with <c>pos</c> 0, and
    /// the position shifts where in the destination buffer the field lands and
    /// not what it holds, so the bytes recorded here are the ones the packet
    /// carries after the two length prefixes at 1207 and 1219-1220.
    ///
    /// <c>crates/ferroan-scene/src/inventory_transfer.rs</c>'s <c>text_field</c>
    /// is the port, and its test compares against this block rather than
    /// against literals written beside the function. The name field is at most
    /// 255 bytes and is recorded whole; the message field is at most 1,024 and
    /// in every recorded case is a run of one or two bytes, so it is recorded
    /// as a digest beside its length, which is what carries the cut.
    /// </summary>
    static object TextFieldCuts()
    {
        string[] inputs =
        [
            // The pair the fixture's own cases record, so the recording covers
            // the values this row actually sends.
            "Fixture Sender",
            "here you go",
            // Empty, a lone NUL, an embedded NUL that is not the end of the
            // text, and a field whose last byte is already one.
            "",
            "\0",
            "ab\0cd",
            "ab\0",
            // Past the name field's destination and inside the message field's.
            new string('a', 300),
            // The name field's character boundary: 253 ASCII bytes leave one of
            // the 254 the cut allows, so the two-byte character does not fit
            // and ends it.
            new string('a', 253) + "é",
            // A wide character cut mid-field, where the boundary lands on an
            // odd byte count.
            new string('é', 200),
            // Past the message field's destination, and the same boundary one
            // level up.
            new string('a', 1025),
            new string('a', 1023) + "é",
        ];

        static (int Length, byte[] Bytes) Cut(string text, int max)
        {
            var buffer = new byte[max];
            int length = Util.osUTF8Getbytes(text, buffer, max, true);
            if (length < 0 || length > max)
            {
                throw new InvalidOperationException(
                    $"osUTF8Getbytes returned {length} for a destination of {max}");
            }
            return (length, buffer.AsSpan(0, length).ToArray());
        }

        return new
        {
            name = new
            {
                max = NameMax,
                fields = inputs.Select(text =>
                {
                    var (length, bytes) = Cut(text, NameMax);
                    return (object)new { text, length, hex = Convert.ToHexString(bytes) };
                }).ToArray(),
            },
            message = new
            {
                max = MessageMax,
                fields = inputs.Select(text =>
                {
                    var (length, bytes) = Cut(text, MessageMax);
                    return (object)new
                    {
                        text,
                        length,
                        sha256 = Convert.ToHexString(
                            System.Security.Cryptography.SHA256.HashData(bytes)),
                    };
                }).ToArray(),
            },
        };
    }

    /// <summary>
    /// What the pin's own <c>Util.FieldToString</c> returns for the byte arrays
    /// a viewer's <c>FromAgentName</c> field can carry (Q625): the printable
    /// branch decodes all but the last byte and cuts at the first NUL, CR or LF
    /// (<c>CleanString</c>, <c>Util.cs</c> 2323-2331), and any other byte —
    /// every non-ASCII UTF-8 name among them — makes the whole field a hex dump
    /// (<c>Util.cs</c> 1680-1740), rows of sixteen separated by the host's
    /// newline. <c>LLClientView.cs</c> 9132 reads the give packet's name through
    /// it and 1206 writes the result back, so the recipient's packet carries
    /// what this records. The one-argument overload (1659-1661) passes an empty
    /// field name, so no line carries a prefix.
    ///
    /// <c>crates/ferroan-protocol/src/lib.rs</c>'s <c>field_to_string</c> is the
    /// port, and
    /// <c>the_recorded_field_to_string_is_the_pinned_decoder</c> in
    /// <c>crates/ferroan-scene/src/inventory_transfer.rs</c> compares it against
    /// this block rather than against literals written beside the function. The
    /// dump's row separator is <c>Environment.NewLine</c> in the pin and the
    /// host's in the port, so the comparison folds CRLF to LF on both sides:
    /// this recording is the Linux pin's.
    /// </summary>
    static object FieldToStringCuts()
    {
        string[] inputs =
        [
            // The pair the fixture's own cases record, so the recording covers
            // the values this row actually sends.
            "Fixture Sender\0",
            // The three inputs the review of Q625 named: a non-ASCII name, an
            // embedded LF, and an unterminated name whose last byte goes.
            "Zoë Resident\0",
            "Giver\nX\0",
            "Giver",
            // The printable branch's other edges: empty, a lone NUL, an
            // embedded NUL that is not the end, a CR cut, and a tab kept.
            "",
            "\0",
            "ab\0cd\0",
            "a\rb",
            "tab\there",
            // The dump's ASCII column stops below `~`, which the printability
            // test keeps: 0x7E renders as a dot inside the dump.
            "a~bé",
            // A field past one row runs to several, which is what pins the
            // separator.
            new string('é', 20),
        ];

        return new
        {
            fields = inputs.Select(text => (object)new
            {
                text,
                output = Util.FieldToString(Encoding.UTF8.GetBytes(text)),
            }).ToArray(),
        };
    }

    /// <summary>
    /// What the pin's own <c>OpenMetaverse.Utils.BytesToString</c> returns for
    /// the ten inputs the give packet's message field can carry (Q625). It drops
    /// exactly one trailing NUL, keeps every embedded and leading one, and
    /// decodes the rest as UTF-8 lossily, so an invalid byte becomes U+FFFD
    /// rather than a refusal or a truncation. <c>LLClientView.cs</c> 9133 reads
    /// the message through it, beside the name at 9132 which goes through
    /// <c>Util.FieldToString</c>, and <c>crates/ferroan-client</c>'s
    /// <c>message_str</c> is the port, compared against this block by
    /// <c>the_offer_message_takes_the_pins_bytes_to_string</c>.
    ///
    /// The output is recorded as UTF-8 hex and not as a string, unlike the
    /// <c>fieldToString</c> block above: that block's non-ASCII inputs take the
    /// pin's hex-dump branch and so return ASCII, while this decode returns
    /// U+FFFD for an invalid byte and keeps a NUL, and
    /// <c>fixtures/give/cases.json</c> is pure ASCII. The input is recorded as
    /// hex too, because one of the ten is not valid UTF-8 and cannot be written
    /// as a JSON string at all.
    /// </summary>
    static object BytesToStringCuts()
    {
        // The same ten the circuit test drives through the real packet path, in
        // the same order, so a hex match is a one-to-one correspondence.
        (string Label, byte[] Bytes)[] inputs =
        [
            // No trailing NUL: the field is the text.
            ("plain", "plain"u8.ToArray()),
            // Empty, and a lone NUL: that one NUL is the terminator, so both
            // decode to the empty string.
            ("empty", []),
            ("lone-nul", [0]),
            // An embedded NUL is kept, and with no trailing one nothing drops.
            ("embedded-nul", "ab\0cd"u8.ToArray()),
            // The fixture's own message: embedded NUL kept, one trailing NUL drops.
            ("fixture-message", "here\0you go\0"u8.ToArray()),
            // TWO trailing NULs: the pin drops exactly one and the other stays,
            // which is what separates that from dropping all of them.
            ("two-trailing-nuls", "here\0you go\0\0"u8.ToArray()),
            ("trailing-nul", "trailing\0"u8.ToArray()),
            // A leading NUL is just an embedded one: kept, the trailing one drops.
            ("leading-nul", "\0lead\0"u8.ToArray()),
            // 0xFF is not valid UTF-8, so the decode is lossy.
            ("invalid-utf8", new byte[] { (byte)'a', 0xFF, (byte)'b', 0 }),
            // A multi-byte character survives the decode and the NUL still drops.
            ("two-byte-utf8", "é\0"u8.ToArray()),
        ];

        return new
        {
            fields = inputs.Select(i => (object)new
            {
                label = i.Label,
                hex = Convert.ToHexString(i.Bytes),
                output = Convert.ToHexString(
                    Encoding.UTF8.GetBytes(OpenMetaverse.Utils.BytesToString(i.Bytes))),
            }).ToArray(),
        };
    }
}

static class CrcBytes
{
    /// <summary>The four big-endian bytes the LLSD XML encoder writes a uint as.</summary>
    public static byte[] ToBigEndianBytes(this uint value) =>
    [
        (byte)(value >> 24), (byte)(value >> 16), (byte)(value >> 8), (byte)value,
    ];
}

/// <summary>Only service, viewer and account inputs are supplied. Unknown calls fail the run.</summary>
public class InputProxy : DispatchProxy
{
    Func<string, object[], object> read;
    public static T For<T>(Func<string, object[], object> read) where T : class
    {
        T proxy = Create<T, InputProxy>();
        ((InputProxy)(object)proxy).read = read;
        return proxy;
    }
    protected override object Invoke(MethodInfo method, object[] args) => read(method.Name, args);
}
