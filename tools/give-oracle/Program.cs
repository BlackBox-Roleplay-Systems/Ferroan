// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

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
using OpenSim.Region.ClientStack.LindenCaps;
// Q941: `LLClientView`, `LLUDPServer`, `LLUDPClient` and `ThrottleRates`, the four
// the writer harness reaches. See `GiveOracle.csproj`.
using OpenSim.Region.ClientStack.LindenUDP;
using OpenSim.Region.CoreModules.Avatar.Inventory.Transfer;
using OpenSim.Region.CoreModules.World.Permissions;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Services.Interfaces;
using Mask = OpenSim.Framework.PermissionMask;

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
    /// Q941: one `Scene.CreateNewInventoryItem` invocation — 1733's public
    /// overload over the private core at 1745-1786 — as `InventoryAccessModule`'s
    /// default branch raises it (289-294). There is no packet in this case: the
    /// module is the caller, and its own gates (170's create permission, 173-183's
    /// folder reads and owner test, 185-197's transaction handling, 199's presence
    /// test) are the road's and not the entry's, so `ObserveCreate` records the
    /// entry and installs the presence 199 guarantees rather than asking about
    /// it. The five arguments below are what a create request carries that the
    /// entry reads off it.
    /// </summary>
    record CreateCase(
        string Name,
        uint CallbackId,
        /// The packet's folder: what 616's first add names and what 658's
        /// `originalFolder.IsNotZero()` tests.
        string FolderId,
        string ItemName,
        /// The new item's asset type, and the value 628's `Enum.IsDefined` tests
        /// against `FolderType`.
        sbyte AssetType,
        /// The new item's inventory type, which is what the core's
        /// `AnimationSet.enforceItemPermitions` test (1774) reads.
        sbyte InvType,
        string Description = "",
        /// Q941: as in `LinkCase` and `CopyCase` — the fake's `AddItem` answers
        /// false on this case's FIRST call and true on the second, so the fallback
        /// walks and `ChangePlacement` (674-688) runs ahead of 1777's reply. Every
        /// other create case would answer true on the first call; this is the one
        /// that walks the fallback the review's FIX 6 asked to be recorded.
        bool RefuseFirstAdd = false);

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

    /// <summary>
    /// The session the rig's <c>WriterHarness</c> names for the three cases that
    /// walk 661's fallback — the link's, the copy's and the create's
    /// <c>RefuseFirstAdd</c> case — and which 13574's <c>SessionID</c> therefore
    /// carries into the removal element. The rig's viewer has no circuit to take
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
    /// Q941: the creates, for the review's FIX 6. One case, because one shape is
    /// what witnessing the entry's successful fallback needs: the packet's folder
    /// is `EditFolderB` (...C1), the fake refuses 616's add once, 628's test holds
    /// on `AssetType.Object` (6, a declared `FolderType`), 629's folder-for-type
    /// answers the "objects" folder, 652's second add stores it, 658's
    /// `originalFolder` is the packet's ...C1 and `ChangePlacement` tells the
    /// viewer where the item landed ahead of 1777's reply at the case's callback
    /// id. Q911's Rust implementation of the create road is unmerged, so nothing
    /// replays this section yet; the recording is the pin's own and stands on its
    /// own, which is what the FIX asked for — the create recording made
    /// independently of the Rust implementation.
    /// </summary>
    static readonly CreateCase[] Creates =
    [
        new(
            "create-the-first-add-is-refused",
            28, EditFolderB.ToString(), "A Created Object",
            (sbyte)AssetType.Object, (sbyte)InventoryType.Object,
            RefuseFirstAdd: true),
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
        // Q941: the create entry point's recording, made independently of Q911's
        // Rust implementation, which is unmerged. Nothing replays this section yet.
        var createRows = Creates.Select(input => new { input, expected = ObserveCreate(input) }).ToArray();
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
                    // Q941: the create entry point's own recording of the fallback
                    // `InventoryAccessModule`'s road reaches, ahead of 1777's
                    // reply. Q911's Rust implementation is unmerged and nothing
                    // replays it yet; the section is the pin's and stands alone.
                    creates = createRows,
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
            + $" + {updateRows.Length} updates + {copyRows.Length} copies + {linkRows.Length} links {args[0]} passed");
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
        // equals` fall-through below. Q912's three are, so a differing update, copy
        // or link names its own case instead of reporting the whole array.
        if (path is "fixture.cases" or "fixture.responses" or "fixture.moves"
            or "fixture.updates" or "fixture.copies" or "fixture.links")
        {
            string kind = path switch
            {
                "fixture.cases" => "case",
                "fixture.responses" => "response case",
                "fixture.moves" => "move case",
                "fixture.updates" => "update case",
                "fixture.copies" => "copy case",
                _ => "link case",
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
    /// Q941: what the pin's <c>Scene.CreateNewInventoryItem</c> — 1733's public
    /// overload over the private core at 1745-1786 — does over a fake inventory
    /// service, a fake viewer and a real presence, which is the entry point
    /// `InventoryAccessModule`'s default branch calls (289-294). The review's
    /// FIX 6 asked for this recording beside the copy road's, and for it to be made
    /// independently of Q911's Rust implementation, which is unmerged.
    ///
    /// The masks, the zero asset id, the zero flags and the empty creator data are
    /// the module's default branch's own for an object: `Object` (6) matches no arm
    /// of 224's `switch` and falls to its `default`, so `flags` stays 0 and the
    /// call carries `AllAndExport` (0x9e000) as base and current, 0 as everyone and
    /// group, and the packet's next-owner mask — `AllAndExport` here, as a create
    /// request that means what it says carries. The creator id is the agent's own,
    /// as 290 passes, and the creation date is the run's own clock, as a viewer's
    /// packet carries one; `DescribeNew`'s `creationDateIsNow` is what the core's
    /// stamp (1769's `CreationDate = creationDate`) witnesses. The module's own
    /// gates are the road's and not the entry's, so this records the entry and
    /// installs the presence 199 guarantees rather than asking about it.
    /// </summary>
    static object ObserveCreate(CreateCase c)
    {
        var config = new IniConfigSource();
        var info = new RegionInfo { RegionName = "Fixture" };
        info.RegionSettings.RegionUUID = RegionId;
        info.EstateSettings.ParentEstateID = EstateId;
        var scene = new FixtureScene(info, config);

        var rig = new Rig { Scene = scene, RecordElements = false };

        var items = new Dictionary<UUID, InventoryItemBase>();
        // The counter `CreateCase.RefuseFirstAdd` closes over, as in the two
        // observers above.
        var adds = 0;
        var inventoryService = InputProxy.For<IInventoryService>((m, a) => m switch
        {
            "AddItem" => EditAddItem(rig, items, (InventoryItemBase)a[0], c.RefuseFirstAdd && adds++ == 0),
            "GetFolderForType" => EditFolderForType(rig, (UUID)a[0], (FolderType)a[1]),
            "GetRootFolder" => EditRootFolder(rig, (UUID)a[0]),
            // 680's read, reached only when the fallback's second add succeeded.
            "GetFolder" => EditGetFolder(rig, (UUID)a[0]),
            _ => Unexpected(rig, m),
        });
        rig.Inventory = inventoryService;
        scene.RegisterModuleInterface<IInventoryService>(inventoryService);
        // 1781's alert, reached when both adds were refused.
        scene.SeedDialogModule(EditDialog(rig));
        // The presence constructor's own read, as in `ObserveLink`.
        scene.RegisterModuleInterface<IUserAccountService>(InputProxy.For<IUserAccountService>((m, a) => m switch
        {
            "GetUserAccount" => null,
            _ => Unexpected(rig, m),
        }));
        rig.Events = new EventQueueGetModule();
        rig.Queue = NewQueue(rig);

        // Q941: the writer block the copy's and the link's observers build, for the
        // same reasons, the same queue registration and the same session value.
        WriterHarness writer = null;
        if (c.RefuseFirstAdd)
        {
            scene.RegisterModuleInterface<IEventQueue>(rig.Events);
            writer = new WriterHarness(scene, Sender, WriterSession);
            rig.Writer = writer.View;
        }

        var creator = Client(rig, Sender, "Fixture Creator", "Fixture");
        AddPresence(scene, creator);

        // Q941: the depth the queue stands at before the call, so what is counted
        // and drained below is what the pin's writers put there. Nothing enqueues
        // during setup, so this is zero.
        var queued = rig.Queue.Count;

        // 1733-1743's public overload, called the way the module's default branch
        // calls it. `Now` is passed at call time and not from the case's own
        // initialiser: `Now` is declared below the case arrays, and a static
        // field's initialiser that read it would see zero (the trap
        // `MoveAsset` and `RemoveFolderA` above record).
        scene.CreateNewInventoryItem(
            creator, Sender.ToString(), string.Empty, UUID.Parse(c.FolderId), c.ItemName, c.Description,
            0, c.CallbackId, UUID.Zero, c.AssetType, c.InvType,
            (uint)Mask.AllAndExport, (uint)Mask.AllAndExport, 0, (uint)Mask.AllAndExport, 0, Now);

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
            // Q941: as in the two observers above — how many elements the pin's
            // writers enqueued and their text.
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
    /// Only the three fallback cases build one — the link's, the copy's and the
    /// create's `RefuseFirstAdd` case, one apiece — and only those register the
    /// queue on their scene. Every other case records the same three call strings
    /// through the proxy, and a queue appearing under a recording that does not ask
    /// for it would be a change to a dozen recordings to serve three.
    ///
    /// What the elements are worth is now the bytes as well as the run: the three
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
