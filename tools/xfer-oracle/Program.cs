// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Q735 (P5.18j): Xfer download observations from the pinned XferModule, run
// on the pin's own client stack. The row names the C# sites; every
// observation here runs the pin's own code.
//
// The world is the viewer-bakes pattern: SceneHelpers' scene, a
// TestLLUDPServer that is never started, a real LLUDPClient and a real
// LLClientView, and a real XferModule wired through NewClient (199-204).
// SendXferPacket ends at the non-virtual three-argument SendUDPPacket
// (LLUDPServer.cs 912-922), which TestLLUDPServer does not intercept, so the
// recorded datagrams are dequeued from LLUDPClient's own per-category
// outboxes (156, 513-527) by reflection; each buffer is the pin's
// hand-built SendXferPacket datagram (LLClientView.cs 2991-3038) exactly as
// the socket would see it. The task drip the module reads comes from the
// client's own bucket (GetThrottleSetting, LLUDPClient.cs 771-777) and the
// ping from PingTimeMS (173-183); the cases set them on the real objects.
//
// The three viewer messages enter through the pin's own handlers:
// ConfirmXferPacket dispatches synchronously (8521) and goes through
// ProcessInPacket; HandleRequestXfer (8590) and HandleAbortXfer (8592) are
// queued on the client's JobEngine, which drops jobs before Start()
// (JobEngine.cs 182-185), so the oracle invokes those two handler bodies by
// reflection — the handler code, the FieldToString read (10351) and the
// event wiring are the pin's; only the queueing layer, which carries nothing
// the module can observe, is bypassed.
//
// generate writes fixtures/xfer/observations.json; verify recomputes and
// compares. The resend cases call transfersTimeTick (226-250) with a reading
// ahead of the clock, the way a heartbeat more than a timeout later would;
// the Rust replay drives the same sweeps with the arithmetic made explicit.

using System.Collections;
using System.Net;
using System.Reflection;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Nini.Config;
using OpenMetaverse;
using OpenMetaverse.Packets;
using OpenSim.Framework;
using OpenSim.Region.ClientStack.LindenUDP;
using OpenSim.Region.CoreModules.Agent.Xfer;
using OpenSim.Region.CoreModules.World.Permissions;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Tests.Common;
using Nini.Config;
using OpenSim.Region.CoreModules.Framework.InventoryAccess;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Services.Interfaces;
// The OpenMetaverse package carries its own TokenBucket, so the client
// stack's throttle bucket needs a name of its own here.
using ThrottleBucket = OpenSim.Region.ClientStack.LindenUDP.TokenBucket;
// The gate readings carry the mask the pin's own module reads, and the pin
// names it the same way (`SceneObjectPartInventory.cs` 36) because the
// OpenMetaverse package carries a name of its own.
using PermissionMask = OpenSim.Framework.PermissionMask;

public static class Program
{
    static readonly UUID Agent = UUID.Parse("00000000-0000-4000-8000-000000000735");
    static readonly UUID Session = UUID.Parse("00000000-0000-4000-8000-000000000736");
    static readonly UUID Region = UUID.Parse("00000000-0000-4000-8000-000000000737");
    static readonly UUID VFile = UUID.Parse("00000000-0000-4000-8000-000000000738");
    static readonly IPEndPoint Remote = new IPEndPoint(IPAddress.Loopback, 999);

    // Q856 (P5.103): the task-inventory cases' fixed ids. The pin's own test
    // helpers take the item and asset UUIDs, and `World.AddPrim` fixes the part's
    // and its local id, so the only figure left in a recorded file that a run
    // draws is the file's own random name, which `NormaliseTaskInventoryName`
    // replaces and `name_random` says it did.
    static readonly UUID TiCardItem = UUID.Parse("00000000-0000-4000-8000-0000000000c1");
    static readonly UUID TiCardAsset = UUID.Parse("00000000-0000-4000-8000-0000000000c2");
    static readonly UUID TiScriptItem = UUID.Parse("00000000-0000-4000-8000-0000000000c3");
    static readonly UUID TiScriptAsset = UUID.Parse("00000000-0000-4000-8000-0000000000c4");

    /// The creation date the cases write on every item. `TaskInventoryItem`
    /// leaves it at zero and the file prints whatever it holds, so a fixed
    /// non-zero figure is what says the field is carried and not defaulted.
    const uint TiCreationDate = 1_700_000_000;

    /// `ScriptCompileTargets.LslOnLuauFlag` (`ScriptCompileTarget.cs` 50).
    const uint TiLslOnLuau = 0x0100_0000;

    /// `ScriptCompileTarget.Luau` (24), the subtype a Lua script keeps in the
    /// low byte (`SubtypeMask`, 42).
    const uint TiLuauSubtype = 1;

    /// `PermissionMask.Modify` (`Util.cs`), the one bit the two
    /// partial-permission cases carry on `CurrentPermissions` and neither
    /// carries `PermissionMask.Copy` (0x08000) with it. The two arms of the
    /// switch at `SceneObjectPartInventory.cs` 1624-1637 read that pair
    /// differently and this is the figure that parts them.
    const uint TiModify = 0x0000_4000;

    /// The part's UUID. `SceneHelpers.AddSceneObject` (`SceneHelpers.cs`
    /// 617-628) draws one from `UUID.Random()`, and it lands in the recording
    /// three times over — the file's `obj_id` and `parent_id` lines and the
    /// reply's task id — so [`World.AddPrim`] runs the same three calls with
    /// this fixed id instead.
    static readonly UUID TiPrim = UUID.Parse("00000000-0000-4000-8000-0000000000c5");

    /// Where the region's local-id counter is put back before a case stores its
    /// prim. `Scene` seeds `m_lastAllocatedLocalId` from `Random.Shared`
    /// (`Scene.cs` 870) and `AllocateLocalId` (`SceneBase.cs` 290-292) counts up
    /// from it, so the local id a viewer asks for is random unless the seed is
    /// fixed; this is the field's own default (`SceneBase.cs` 104), which is the
    /// figure a region that had not been reseeded would carry.
    const int TiLocalIdBase = 720_000;

    // Q897: the fixed figures of the four new-script cases. `RezNewScript`
    // (`Scene.Inventory.cs` 2667-2742) draws exactly one UUID of its own — the
    // new item's id at 2707 — and `UUID.Random()` is unseeded, so that one
    // figure cannot be recorded as a value: [`World.RezItemRecord`] substitutes the
    // nil uuid and `item_id_random` says the substitution happened, the way
    // `NormaliseTaskInventoryName` does for the download file's random name.
    // Everything else the cases write is fixed here, so a run that drew a new
    // one would not reproduce.

    /// A folder UUID no part carries, for the case whose `itemBase.Folder`
    /// names nothing: 2670 resolves the part through the scene graph and
    /// 2671-2678 answers null when there is none.
    static readonly UUID RezUnknownFolder = UUID.Parse("00000000-0000-4000-8000-0000000000c6");

    /// The owner of the prim the asker has no Modify on. The gate's
    /// `GetObjectPermissions` compares the asker against `group.OwnerID`
    /// (`PermissionsModule.cs` 958) and the arm a non-owner falls to reads
    /// `EffectiveEveryOnePerms` (984), which `AggregatePerms` clears of Modify
    /// at `SceneObjectGroup.Inventory.cs` 417 — so a stranger is refused on the
    /// pin's own arithmetic and not on a mask the case wrote.
    static readonly UUID RezStranger = UUID.Parse("00000000-0000-4000-8000-0000000000c7");

    /// The two session ids `SceneHelpers.GenerateCommonAgentData`
    /// (`SceneHelpers.cs` 458-474) draws from `UUID.Random()` for the presence
    /// the gate's `GetScenePresence` test (`PermissionsModule.cs` 2450-2453)
    /// needs. Neither lands in the recording; pinning them keeps the login from
    /// being a figure a run draws.
    static readonly UUID RezPresenceSession = UUID.Parse("00000000-0000-4000-8000-0000000000c8");
    static readonly UUID RezPresenceSecureSession = UUID.Parse("00000000-0000-4000-8000-0000000000c9");

    /// The item's creator, distinct from the asker, so the row's `owner_id`
    /// (2716) and `creator_id` (2717) are two figures and a builder that read
    /// one onto the other's line would not match.
    static readonly UUID RezCreator = UUID.Parse("00000000-0000-4000-8000-0000000000ca");

    /// The transaction id the viewer's packet carries. `RezScript`
    /// (2575-2585) takes it and hands it to nothing: the new-script branch at
    /// 2580 passes only `remoteClient.AgentId` and `itemBase`, and the other
    /// branch at 2582 does not take it either. A distinct non-zero figure is
    /// what says the field is carried and unread.
    static readonly UUID RezTransaction = UUID.Parse("00000000-0000-4000-8000-0000000000cb");

    /// The group id the packet's `InventoryBlock` carries. `AddInventoryItem`
    /// (`SceneObjectPartInventory.cs` 1081) overwrites the item's `GroupID` with
    /// the part's own before it stores the item, so the row records the prim's
    /// nil group and not this one; a figure of its own is what witnesses the
    /// overwrite against 2724.
    static readonly UUID RezPacketGroup = UUID.Parse("00000000-0000-4000-8000-0000000000cc");

    /// The local id the packet's `UpdateBlock` carries. `RezScript` hands it to
    /// `RezScriptFromAgentInventory` only (2582), so on the new-script branch it
    /// reaches nothing: the prim is found by `itemBase.Folder` (2670) and the
    /// row's two parent fields are the part's UUID (1078-1079). A local id no
    /// part carries is what says the branch never read it.
    const uint RezUnusedLocalId = 999_999;

    /// The five masks the packet carries, five distinct figures for the reason
    /// the two partial-permission download cases give: with one value on all
    /// five, 2718-2723 could read any packet field onto any row line and the
    /// recording would not say which it did. `RezGroupMask` is the sixth
    /// witness — 2721 comments the assignment out and 2722 writes zero, so the
    /// row's `group_permissions` is 0 while the packet carried 0x00001000.
    const uint RezBaseMask = 0x0000_0100;
    const uint RezOwnerMask = 0x0000_0200;
    const uint RezEveryoneMask = 0x0000_0400;
    const uint RezNextOwnerMask = 0x0000_0800;
    const uint RezGroupMask = 0x0000_1000;

    /// The ids the oracle's own helpers store, so [`World.RezState`] can tell an
    /// item a case put there from the one the pin drew at 2707.
    static readonly HashSet<UUID> RezFixedItemIds = new() { TiCardItem, TiScriptItem };

    const uint LastPacketBit = 0x8000_0000;

    // Q939 (P5.117): the asset-transfer cases' fixed ids, continuing the
    // task-inventory block above. Every figure a recorded file carries is fixed
    // here and nothing a case runs draws a random UUID, so every byte of every
    // recorded datagram reproduces.
    /// The transfer id the viewer puts in every request it sends.
    static readonly UUID XferTransfer = UUID.Parse("00000000-0000-4000-8000-0000000000d1");

    /// A 1500-byte texture: three chunks of 600, 600 and 300 under
    /// `MaxTransferBytesPerPacket` (347), so this is the case that needs more
    /// than one `TransferPacket`.
    static readonly UUID XferPlainAsset = UUID.Parse("00000000-0000-4000-8000-0000000000d2");

    /// An LSLText asset, the one type `AssetReceived` refuses on a direct
    /// request (13364-13366).
    static readonly UUID XferScriptAsset = UUID.Parse("00000000-0000-4000-8000-0000000000d3");

    /// An id nothing stored: the null `AssetService.Get` answers and
    /// `SendAssetNotFound` (3810-3821) is for.
    static readonly UUID XferMissingAsset = UUID.Parse("00000000-0000-4000-8000-0000000000d4");

    /// A notecard in the viewer's own inventory, with its asset.
    static readonly UUID XferAgentItem = UUID.Parse("00000000-0000-4000-8000-0000000000d5");
    static readonly UUID XferAgentCardAsset = UUID.Parse("00000000-0000-4000-8000-0000000000d6");

    /// A script in the viewer's own inventory, with its asset.
    static readonly UUID XferAgentScriptItem = UUID.Parse("00000000-0000-4000-8000-0000000000d7");
    static readonly UUID XferAgentScriptAsset = UUID.Parse("00000000-0000-4000-8000-0000000000d8");

    /// The estate covenant's asset (`RegionSettings.Covenant`, read at 10216).
    static readonly UUID XferCovenantAsset = UUID.Parse("00000000-0000-4000-8000-0000000000d9");

    /// A texture item in the prim: the one type that reaches the `else` arm at
    /// 10268-10313, whose last check is `tii.AssetID != requestID` (10306).
    static readonly UUID XferOtherItem = UUID.Parse("00000000-0000-4000-8000-0000000000da");
    static readonly UUID XferOtherAsset = UUID.Parse("00000000-0000-4000-8000-0000000000db");

    /// A prim id nothing stored, for the `GetSceneObjectPart` null at 10241.
    static readonly UUID XferMissingPrim = UUID.Parse("00000000-0000-4000-8000-0000000000dc");

    /// An item id the prim does not hold, for `GetInventoryItem`'s null at
    /// 10249.
    static readonly UUID XferMissingItem = UUID.Parse("00000000-0000-4000-8000-0000000000dd");

    /// `FULL_MASK_PERMISSIONS_GENERAL` (`TaskInventoryItem.cs` 40, private), the
    /// default the pin's own test helpers leave on every item's five permission
    /// fields. `CanGetAgentInventoryItem` reads no permission of its own, but the
    /// `else` arm at 10268-10313 reads `tii.CurrentPermissions` and a case that
    /// reaches it needs the field to carry Modify, Copy and Transfer together.
    const uint XferFullPermissions = 2147483647;

    /// The plain asset's byte count and pattern modulus. 1500 bytes over a
    /// modulus of 251 is the figure that makes `CalculateNumPackets` (13386-13399)
    /// answer 3 and leaves the last chunk short, so the recorded statuses are
    /// 0, 0 and 1 rather than three alike.
    const int XferPlainBytes = 1500;
    const int XferPlainModulus = 251;

    public static int Main(string[] args)
    {
        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine("usage: XferOracle generate|verify <directory> --revision <40 hex>");
            return 2;
        }
        string directory = Path.GetFullPath(args[1]);
        // The test scene's service connectors load plugin dlls by bare name,
        // which LoadFrom resolves from the working directory: this one. The
        // fixture path is absolute by then, so the switch is safe.
        Directory.SetCurrentDirectory(AppContext.BaseDirectory);
        TextWriter report = Console.Out;
        try
        {
            Console.SetOut(TextWriter.Null);
            JsonObject document = Capture();
            Console.SetOut(report);
            document["revision"] = args[3];
            string json = document.ToJsonString(new JsonSerializerOptions { WriteIndented = true }) + "\n";
            Directory.CreateDirectory(directory);
            Publish(Path.Combine(directory, "observations.json"), json, args[0]);
            Console.WriteLine("xfer oracle: " + args[0] + " passed");
            return 0;
        }
        catch (Exception error)
        {
            Console.SetOut(report);
            File.WriteAllText(Path.Combine(AppContext.BaseDirectory, "oracle-error.log"), error.ToString());
            Console.Error.WriteLine("xfer oracle failed: " + error.GetType().Name + "; details in scratch oracle-error.log");
            return 1;
        }
        finally
        {
            Console.SetOut(report);
        }
    }

    static void Publish(string path, string text, string action)
    {
        if (action == "generate")
            File.WriteAllText(path, text, new UTF8Encoding(false));
        else if (!File.Exists(path) || File.ReadAllText(path) != text)
            throw new InvalidOperationException(Path.GetFileName(path) + " differs from the C# observation");
    }

    static JsonObject Capture()
    {
        var document = new JsonObject
        {
            ["tool"] = "tools/xfer-oracle",
            ["sources"] = new JsonArray(
                "Source/OpenSim.Region.CoreModules/Agent/Xfer/XferModule.cs",
                "Source/OpenSim.Region.CoreModules/World/Permissions/PermissionsModule.cs",
                "Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs",
                "Source/OpenSim.Region.ClientStack.LindenUDP/LLUDPClient.cs",
                "Source/OpenSim.Region.ClientStack.LindenUDP/ThrottleRates.cs",
                "Source/OpenSim.Region.ClientStack.LindenUDP/LLUDPServer.cs",
                // The new-script cases code the rez packet the way `SendPacketData`
                // does, into a buffer `GetNewUDPBuffer` hands out, so the pooled
                // buffer's length is read from here too.
                "Source/OpenSim.Region.ClientStack.LindenUDP/OpenSimUDPBase.cs",
                "Source/OpenSim.Region.Framework/Scenes/Scene.cs",
                "Source/OpenSim.Region.Framework/Scenes/Scene.Inventory.cs",
                "Source/OpenSim.Region.Framework/Scenes/Scene.Permissions.cs",
                "Source/OpenSim.Region.Framework/Scenes/SceneObjectPartInventory.cs",
                // The six the Q897 new-script cases add: the part and its group
                // the rez resolves and re-permissions, the queue `RezScript`'s
                // last line enqueues on, the item the pin's own handler builds
                // from the packet, and the two default-asset figures
                // `GetDefaultScriptAsset` (211-231) answers with.
                "Source/OpenSim.Region.Framework/Scenes/PriorityQueue.cs",
                "Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.Inventory.cs",
                "Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs",
                "Source/OpenSim.Framework/Constants.cs",
                "Source/OpenSim.Framework/DefaultLuaScript.cs",
                "Source/OpenSim.Framework/InventoryItemBase.cs",
                "Source/OpenSim.Framework/LocklessQueue.cs",
                "Source/OpenSim.Framework/ScriptCompileTarget.cs",
                "Source/OpenSim.Framework/TaskInventoryItem.cs",
                "Source/OpenSim.Framework/Util.cs",
                "Tests/OpenSim.Tests.Common/Helpers/ClientStackHelpers.cs",
                "Tests/OpenSim.Tests.Common/Helpers/SceneHelpers.cs",
                "Tests/OpenSim.Tests.Common/Helpers/TaskInventoryHelpers.cs",
                "Source/OpenSim.Framework/InventoryNodeBase.cs",
                "Source/OpenSim.Region.CoreModules.Framework.InventoryAccess/InventoryAccessModule.cs",
                "Source/OpenSim.Region.CoreModules.ServiceConnectorsOut/Asset/LocalAssetServiceConnector.cs",
                "Source/OpenSim.Region.CoreModules.ServiceConnectorsOut/Inventory/LocalInventoryServiceConnector.cs",
                "Source/OpenSim.Services.AssetService/AssetService.cs",
                "Source/OpenSim.Services.Interfaces/IInventoryService.cs",
                "Tests/OpenSim.Tests.Common/Helpers/AssetHelpers.cs"),
            ["agent"] = Agent.ToString(),
            ["session"] = Session.ToString(),
            // The file pattern every case fills with: byte i is i % modulus,
            // the same pattern the Rust unit tests and the replay use.
            ["pattern"] = "byte i of the file is (i % modulus) as a byte; the modulus names the pattern",
            ["cases"] = new JsonArray(),
            // Q856 (P5.103) records beside the download machine, on the same
            // world and the same outbox drain: what `RequestInventoryFile`
            // (`SceneObjectPartInventory.cs` 1521-1680) answers a viewer's
            // `RequestTaskInventory` (289) with. Kept in its own array so the
            // seventeen download cases and their replay are untouched.
            ["inventory_cases"] = new JsonArray(),
            // Q939 (P5.117) records the asset transfer beside the download
            // machine: what `HandleTransferRequest` (`LLClientView.cs`
            // 10192-10221) and the three sources under it answer a viewer's
            // `TransferRequest` (153) with, and what `HandleTransferAbort`
            // (11586-11588) answers a `TransferAbort` (155). Kept in its own
            // array so the seventeen download cases, the seven task-inventory
            // cases and their two replays are untouched.
            ["transfer_cases"] = new JsonArray(),
            // The two enums the cases name by member and record by value, read
            // off OpenMetaverse 1.2.9's own assemblies rather than typed here:
            // `SourceType` is what the request carries and what `AssetReceived`
            // switches on (13353-13362), and the `AssetType` figures are what
            // `AssetBase.Type` holds and what `AssetReceived`'s one refusal
            // (13365) and `CanGetAgentInventoryItem`'s two gates (1362, 1370)
            // compare against.
            ["transfer_types"] = new JsonObject
            {
                ["source_asset"] = (int)SourceType.Asset,
                ["source_sim_inventory_item"] = (int)SourceType.SimInventoryItem,
                ["source_sim_estate"] = (int)SourceType.SimEstate,
                ["asset_texture"] = (sbyte)AssetType.Texture,
                ["asset_notecard"] = (sbyte)AssetType.Notecard,
                ["asset_lsl_text"] = (sbyte)AssetType.LSLText,
                ["inventory_type_texture"] = (int)InventoryType.Texture,
                ["inventory_type_notecard"] = (int)InventoryType.Notecard,
                ["inventory_type_lsl"] = (int)InventoryType.LSL,
            },
            // Q897 records a third array beside the other two, for the same
            // reason Q856 kept `inventory_cases` out of `cases`: what it runs is
            // neither the download machine nor a download answer. These four
            // cases drive the viewer's "New Script" through the pin's own
            // `HandleRezScript` into `Scene.RezScript` (2575-2585) and its
            // new-script branch `RezNewScript` (2667-2742), and record the task
            // inventory row that leaves and the prim it landed in. Kept apart so
            // the seventeen download cases and the seven inventory cases replay
            // byte-identically and the two suites that read them are untouched.
            ["rez_script_cases"] = new JsonArray(),
        };
        var cases = (JsonArray)document["cases"];
        foreach (Func<JsonObject> build in new Func<JsonObject>[]
        {
            StopAndWaitWalk,
            EmptyFile,
            ExactMultiple,
            CappedBurst,
            SixPacketBurst,
            PingHighClamp,
            PingLowClamp,
            DripBelowMtu,
            ResendToDrop,
            AbortMidWalk,
            DuplicateId,
            UnknownName,
            StaleAckWalk,
            AckPastLastStalls,
            ReplacementData,
            TwoTransfersResend,
            ExpirySweepRefsSurvive,
        })
        {
            cases.Add(build());
        }
        var inventoryCases = (JsonArray)document["inventory_cases"];
        foreach (Func<JsonObject> build in new Func<JsonObject>[]
        {
            TaskInventoryNoItems,
            TaskInventoryNotecard,
            TaskInventoryScriptPlain,
            TaskInventoryScriptLuau,
            TaskInventoryDenyAssets,
            TaskInventoryNotecardPartialPerms,
            TaskInventoryScriptPartialPerms,
        })
        {
            inventoryCases.Add(build());
        }
        var transferCases = (JsonArray)document["transfer_cases"];
        foreach (Func<JsonObject> build in new Func<JsonObject>[]
        {
            TransferAssetPlain,
            TransferAssetScript,
            TransferAssetNotFound,
            TransferPrimNotecard,
            TransferPrimNotecardDenied,
            TransferPrimScript,
            TransferPrimScriptDenied,
            TransferPrimMissing,
            TransferPrimTypeMismatch,
            TransferAgentItem,
            TransferAgentItemUnknown,
            TransferAgentItemScriptDenied,
            TransferEstateCovenant,
            TransferBypassInventoryItem,
            TransferAbortIgnored,
        })
        {
            transferCases.Add(build());
        }
        var rezScriptCases = (JsonArray)document["rez_script_cases"];
        foreach (Func<JsonObject> build in new Func<JsonObject>[]
        {
            RezScriptNewLsl,
            RezScriptNameTaken,
            RezScriptNoModify,
            RezScriptUnknownObject,
        })
        {
            rezScriptCases.Add(build());
        }
        return document;
    }

    #region The world

    /// One region's download machine on the pin's own client stack: the
    /// viewer-bakes wiring, the module NewClient-subscribed to that viewer,
    /// and the reflection handles the outbox drain, the drip setting and the
    /// state dump read through. One world per case, so no case inherits
    /// another's files or transfers.
    sealed class World : IDisposable
    {
        public readonly TestLLUDPServer Udp;
        public readonly LLUDPClient Client;
        public readonly LLClientView View;
        public readonly XferModule Module;

        /// The region the world was built on (Q856). The download cases never
        /// read it; the task-inventory cases reach `Scene.XferManager` and
        /// `Scene.SubscribeToClientInventoryEvents` through it.
        public readonly Scene Scene;

        /// The stored prim the Q856 cases ask about, set by [`AddPrim`].
        public SceneObjectPart Prim;

        readonly FieldInfo buckets = Field("m_throttleCategories");
        readonly FieldInfo outboxes = Field("m_packetOutboxes");
        readonly FieldInfo newFiles = typeof(XferModule).GetField("NewFiles", BindingFlags.NonPublic | BindingFlags.Instance);
        readonly FieldInfo transfers = typeof(XferModule).GetField("Transfers", BindingFlags.NonPublic | BindingFlags.Instance);
        readonly PropertyInfo dripRate = typeof(ThrottleBucket).GetProperty("RequestedDripRate");
        static readonly MethodInfo HandleRequest = Handler("HandleRequestXfer");
        static readonly MethodInfo HandleAbort = Handler("HandleAbortXfer");
        static readonly MethodInfo HandleTaskInventory = Handler("HandleRequestTaskInventory");
        static readonly Dictionary<string, FieldInfo> WalkFields = new();

        /// The region's local-id counter, the one field here that is written, and
        /// written only before a case stores its prim: `Scene` seeds it from
        /// `Random.Shared` (`Scene.cs` 870) and the local id a viewer asks for
        /// lands in the recording. See [`TiLocalIdBase`].
        readonly FieldInfo localIdSeed = SceneField("m_lastAllocatedLocalId");

        /// The five file-cache fields `RequestInventoryFile` keeps on the
        /// inventory object (`SceneObjectPartInventory.cs` 44-49 and the serial
        /// at 62). All are private or protected, so the recording reads them
        /// through reflection; nothing here writes one.
        readonly FieldInfo invSerial = InvField("m_inventorySerial");
        readonly FieldInfo invFileData = InvField("m_inventoryFileData");
        readonly FieldInfo invFileName = InvField("m_inventoryFileName");
        readonly FieldInfo invFileNameBytes = InvField("m_inventoryFileNameBytes");
        readonly FieldInfo invFileNameSerial = InvField("m_inventoryFileNameSerial");
        readonly FieldInfo invPrivileged = InvField("m_inventoryPrivileged");

        static FieldInfo Field(string name) =>
            typeof(LLUDPClient).GetField(name, BindingFlags.NonPublic | BindingFlags.Instance)
            ?? throw new InvalidOperationException($"LLUDPClient has no field {name}");

        static MethodInfo Handler(string name) =>
            typeof(LLClientView).GetMethod(name, BindingFlags.NonPublic | BindingFlags.Static)
            ?? throw new InvalidOperationException($"LLClientView has no handler {name}");

        static FieldInfo InvField(string name) =>
            typeof(SceneObjectPartInventory).GetField(name, BindingFlags.NonPublic | BindingFlags.Instance)
            ?? throw new InvalidOperationException($"SceneObjectPartInventory has no field {name}");

        /// `m_lastAllocatedLocalId` is declared on `SceneBase`, not on `Scene`, and
        /// `GetField` does not walk base classes for an instance field, so the
        /// declaring type is named here rather than reached through `Scene`.
        static FieldInfo SceneField(string name) =>
            typeof(SceneBase).GetField(name, BindingFlags.NonPublic | BindingFlags.Instance)
            ?? throw new InvalidOperationException($"SceneBase has no field {name}");

        public static World Open()
        {
            var scene = new SceneHelpers().SetupScene("XferOracle", Region, 1000, 1000);
            TestLLUDPServer udp = ClientStackHelpers.AddUdpServer(scene);
            var client = new LLUDPClient(udp, udp.ThrottleRates, udp.Throttle, 1, Agent, Remote, 0, 0);
            var session = new AuthenticateResponse { Authorised = true, LoginInfo = new Login() };
            var view = new LLClientView(scene, udp, client, session, Agent, Session, 1);
            var module = new XferModule();
            module.Initialise(null);
            // The pin's own wiring (199-204): the module subscribes to the
            // client's three xfer events, so the handlers below reach it
            // through the events and nothing in between.
            module.NewClient(view);
            return new World(udp, client, view, module, scene);
        }

        World(TestLLUDPServer udp, LLUDPClient client, LLClientView view, XferModule module, Scene region)
        {
            Udp = udp;
            Client = client;
            View = view;
            Module = module;
            Scene = region;
            if (newFiles == null || transfers == null || dripRate == null)
                throw new InvalidOperationException("a reflection handle was missing");
        }

        public void Dispose()
        {
            try
            {
                // The recorded packets are already taken; closing stops
                // whatever the client view started, as the viewer-bakes Wire
                // does.
                View.Close(false, true);
            }
            catch (Exception)
            {
            }
        }

        ThrottleBucket TaskBucket =>
            ((ThrottleBucket[])buckets.GetValue(Client))[(int)ThrottleOutPacketType.Task];

        /// The task drip the module reads at a request (269): the case sets
        /// the real bucket's RequestedDripRate, and the reflection is the
        /// only way below LLUDPServer.MTU's floor (ForceThrottleSetting,
        /// LLUDPClient.cs 765-769).
        public void SetDrip(int rate) => dripRate.SetValue(TaskBucket, (float)rate);

        /// The effective drip, as (int)RequestedDripRate reads it (771-777).
        public int Drip() => (int)(float)dripRate.GetValue(TaskBucket);

        public void SetPing(int ms) => Client.m_pingMS = ms;

        /// The ping the module reads at a request (270): PingTimeMS (173-183).
        public int Ping() => Client.PingTimeMS;

        /// The viewer's request, through HandleRequestXfer (10348-10352): the
        /// id and the name through Util.FieldToString, and nothing else — the
        /// upload-direction fields carry distinct values so a misread position
        /// would show. The name is NUL-padded as the viewer's fixed-length
        /// field is; FieldToString drops the last byte (1700).
        public void Request(ulong id, string fileName)
        {
            var packet = new RequestXferPacket();
            packet.XferID.ID = id;
            packet.XferID.Filename = Encoding.UTF8.GetBytes(fileName + "\0");
            packet.XferID.FilePath = 2;
            packet.XferID.DeleteOnCompletion = true;
            packet.XferID.UseBigPackets = true;
            packet.XferID.VFileID = VFile;
            packet.XferID.VFileType = -3;
            HandleRequest.Invoke(null, new object[] { View, packet });
        }

        /// The viewer's ack, through ProcessInPacket: ConfirmXferPacket
        /// dispatches synchronously (8521), so this is the pin's real entry
        /// point. The packet number keeps its high bit here; the module masks
        /// it (441).
        public void Confirm(ulong id, uint packet)
        {
            var confirm = new ConfirmXferPacketPacket();
            confirm.XferID.ID = id;
            confirm.XferID.Packet = packet;
            View.ProcessInPacket(confirm);
        }

        /// The viewer's abort, through HandleAbortXfer (10366-10370), which
        /// reads the id and nothing else.
        public void Abort(ulong id)
        {
            var packet = new AbortXferPacket();
            packet.XferID.ID = id;
            packet.XferID.Result = 5;
            HandleAbort.Invoke(null, new object[] { View, packet });
        }

        public bool Add(string fileName, byte[] data) => Module.AddNewFile(fileName, data);

        #region Q856: the task inventory on the same world

        /// <summary>
        /// The name the rebuild chose, so a second request can be seen to
        /// re-register under it rather than under a fresh one.
        /// </summary>
        string lastReplyName;

        /// Wire the region so `Scene.RequestTaskInventory`
        /// (`Scene.Inventory.cs` 1882-1890) reaches the module: `Scene.XferManager`
        /// (`Scene.cs` 316, which `SetModuleInterfaces` 1698 fills from
        /// `RequestModuleInterface<IXfer>()` — null here, because the module was
        /// built directly and never registered) and the client's
        /// `OnRequestTaskInventory` (`Scene.cs` 3670-3691). The download cases
        /// never call this, so their worlds are exactly as they were.
        ///
        /// `denyEdit` subscribes the one handler the pin's permissions façade
        /// enumerates and answers false. The test scene carries no permissions
        /// module — `SceneHelpers.SetupScene` adds only the `GodsModule`
        /// (`SceneHelpers.cs` 160-162) — so `Scene.Permissions.CanEditObjectInventory`
        /// (`Scene.Permissions.cs` 512-524) answers true for everyone and the
        /// gate at 1564 never says no. What the handler stands in for is
        /// `PermissionsModule.CanEditObjectInventory` (1390-1403) for an agent
        /// who may not edit the object; everything from 1564 on is the pin's.
        public void PrepareTaskInventory(bool denyEdit)
        {
            Scene.XferManager = Module;
            Scene.SubscribeToClientInventoryEvents(View);
            if (denyEdit)
                Scene.Permissions.OnEditObjectInventory += (objectID, editorID) => false;
        }

        /// Store one prim in the region. These are the three calls
        /// `SceneHelpers.AddSceneObject(Scene, name, ownerId)` (`SceneHelpers.cs`
        /// 617-628) makes, with the two random figures it draws replaced by the
        /// case's own: `UUID.Random()` for the part's id becomes [`TiPrim`], and
        /// the local-id counter `Scene` seeded from `Random.Shared` (`Scene.cs`
        /// 870) is put back at [`TiLocalIdBase`] so `AllocateLocalId`
        /// (`SceneBase.cs` 290-292) hands out a fixed local id. Both land in the
        /// recording — the UUID on the file's `obj_id` and `parent_id` lines and
        /// on the reply's task id, the local id in the request the case sends —
        /// so a run that drew a new one would not reproduce.
        ///
        /// The owner is the case's, which is what `GetObjectPermissions`
        /// (`PermissionsModule.cs` 933-985) compares the asker against.
        public SceneObjectPart AddPrim(UUID ownerId, string name)
        {
            localIdSeed.SetValue(Scene, TiLocalIdBase);
            SceneObjectGroup group = new(SceneHelpers.CreateSceneObjectPart(name, TiPrim, ownerId));
            Scene.AddNewSceneObject(group, true);
            group.InvalidateDeepEffectivePerms();
            Prim = group.RootPart;
            return Prim;
        }

        /// The viewer's request through `HandleRequestTaskInventory`
        /// (10592-10596), which the pin queues on the client's async packet
        /// processor (8610 and 777-789) — the same queueing layer the two xfer
        /// handlers above are invoked past. The packet carries one field,
        /// `InventoryData.LocalID`, and the handler reads nothing else.
        ///
        /// What OpenMetaverse serialises for the packet comes back with it, so
        /// the replay's decode test reads bytes the C# package wrote rather than
        /// bytes Ferroan's own encoder wrote. `ToBytes()` is the same call the
        /// pin's send path makes (`LLUDPServer.cs` 705) and it runs before the
        /// handler queues the packet, so nothing the handler holds is read after
        /// the queueing.
        public byte[] RequestTaskInventory(uint localId)
        {
            var packet = new RequestTaskInventoryPacket();
            packet.InventoryData.LocalID = localId;
            byte[] wire = packet.ToBytes();
            HandleTaskInventory.Invoke(null, new object[] { View, packet });
            return wire;
        }

        /// The gate's two readings, taken the way 1556 and 1564 take them:
        /// `client.SceneAgent is ScenePresence sp && sp.IsViewerUIGod`, and
        /// `Scene.Permissions.CanEditObjectInventory(m_part.UUID, client.AgentId)`.
        public JsonObject TaskInventoryGate()
        {
            bool isVGod = View.SceneAgent is ScenePresence sp && sp.IsViewerUIGod;
            return new JsonObject
            {
                ["is_vgod"] = isVGod,
                ["include_assets"] = Scene.Permissions.CanEditObjectInventory(Prim.UUID, View.AgentId),
            };
        }

        /// `m_inventorySerial` (62), read through reflection because the property
        /// that exposes it is `protected internal`.
        public uint InventorySerial() => (uint)invSerial.GetValue(Prim.Inventory);

        /// The item as the pin stored it, read back off `TaskInventoryItem`
        /// after `AddInventoryItem` has set `ParentID`, `ParentPartID`, `Name`
        /// and `GroupID` (1072-1090). `Description` is null on every item the
        /// test helpers add, and the file prints it as empty.
        public static JsonObject ItemRecord(TaskInventoryItem item) => new()
        {
            ["item_id"] = item.ItemID.ToString(),
            ["asset_id"] = item.AssetID.ToString(),
            ["name"] = item.Name,
            ["description"] = item.Description ?? string.Empty,
            ["type"] = item.Type,
            ["inv_type"] = item.InvType,
            ["flags"] = item.Flags,
            ["base_permissions"] = item.BasePermissions,
            ["current_permissions"] = item.CurrentPermissions,
            ["group_permissions"] = item.GroupPermissions,
            ["everyone_permissions"] = item.EveryonePermissions,
            ["next_permissions"] = item.NextPermissions,
            ["creator_id"] = item.CreatorID.ToString(),
            ["last_owner_id"] = item.LastOwnerID.ToString(),
            ["group_id"] = item.GroupID.ToString(),
            ["owner_id"] = item.OwnerID.ToString(),
            ["creation_date"] = item.CreationDate,
        };

        /// The five cache fields (44-48 and 62) and the download engine's own
        /// content, which is what the reply's name has to match.
        public JsonObject TaskInventoryState()
        {
            object inventory = Prim.Inventory;
            byte[] data = (byte[])invFileData.GetValue(inventory);
            byte[] nameBytes = (byte[])invFileNameBytes.GetValue(inventory);
            string name = (string)invFileName.GetValue(inventory);

            var files = new JsonArray();
            var table = (IDictionary)newFiles.GetValue(Module);
            var names = new List<string>();
            foreach (DictionaryEntry entry in table)
                names.Add((string)entry.Key);
            names.Sort(StringComparer.Ordinal);
            foreach (string file in names)
            {
                object fileData = table[file];
                Type type = fileData.GetType();
                byte[] bytes = (byte[])type.GetField("Data").GetValue(fileData);
                files.Add(new JsonObject
                {
                    ["name"] = NormaliseTaskInventoryName(file, out bool random),
                    ["name_random"] = random,
                    ["refs"] = (int)type.GetField("refsCount").GetValue(fileData),
                    ["data_len"] = bytes.Length,
                    // The text the engine holds, as the viewer would download
                    // it. `data_len` is the pin's own byte count and the two
                    // are compared in the replay, so a `Utils.StringToBytes`
                    // that truncated or re-encoded would show.
                    ["text"] = Encoding.UTF8.GetString(bytes),
                });
            }

            string fileName = NormaliseTaskInventoryName(name, out bool nameRandom);
            return new JsonObject
            {
                ["serial"] = InventorySerial(),
                ["file_name"] = fileName,
                ["name_random"] = nameRandom,
                // The field's own byte count, which is what `SendTaskInventory`
                // (2981) puts in the packet and what the reply's `name_len`
                // repeats: 51 for a 50-byte name, because `Utils.StringToBytes`
                // terminates it.
                ["file_name_bytes_len"] = nameBytes.Length,
                // The field's bytes with the random UUID in the name replaced as
                // `file_name` is. The two are the same figure by construction
                // here — the normalisation only substitutes 36 characters for 36
                // — and the replay compares its own `file_name_bytes` against
                // this one and against `file_name` plus a zero byte.
                ["file_name_bytes"] =
                    Convert.ToHexString(Encoding.UTF8.GetBytes(fileName)).ToLowerInvariant(),
                ["file_name_serial"] = (uint)invFileNameSerial.GetValue(inventory),
                ["privileged"] = (int)invPrivileged.GetValue(inventory),
                ["data_len"] = data.Length,
                ["files"] = files,
            };
        }

        /// The `ReplyTaskInventory` datagrams the outboxes hold, each read as
        /// the layout `SendTaskInventory` (2971-2988) writes over the
        /// hand-built header (2964-2969). Same drain as [`Drain`]: the three-
        /// argument `SendUDPPacket` (LLUDPServer.cs 912-922) is not virtual, so
        /// `TestLLUDPServer` does not intercept it and the bytes land in
        /// `LLUDPClient`'s per-category outbox exactly as the xfer packets do.
        public JsonArray DrainReplies()
        {
            var sent = new JsonArray();
            Array boxes = (Array)outboxes.GetValue(Client);
            for (int slot = 0; slot < boxes.Length; slot++)
            {
                var queue = (DoubleLocklessQueue<OutgoingPacket>)boxes.GetValue(slot);
                while (queue.Dequeue(out OutgoingPacket packet))
                {
                    byte[] data = new byte[packet.Buffer.DataLength];
                    Array.Copy(packet.Buffer.Data, data, data.Length);
                    sent.Add(ReplyRecord(slot, packet.Category, data, Prim.UUID));
                }
            }
            return sent;
        }

        JsonObject ReplyRecord(int slot, ThrottleOutPacketType category, byte[] data, UUID partUuid)
        {
            // The header is ten bytes (2964-2969), the task id sixteen (2979),
            // the serial two (2980), the name's length one (2981) and the name
            // itself from 29 to DataLength (2982-2986).
            if (data.Length < 29)
                throw new InvalidOperationException($"the reply is {data.Length} bytes, short of its 29-byte header");
            int nameLen = data[28];
            if (data.Length != 29 + nameLen)
                throw new InvalidOperationException(
                    $"the reply is {data.Length} bytes but declares a {nameLen}-byte name");
            string name = Encoding.UTF8.GetString(data, 29, nameLen);
            bool repeats = lastReplyName is not null && lastReplyName == name;
            lastReplyName = name;
            return new JsonObject
            {
                ["slot"] = slot,
                ["category"] = (int)category,
                ["flags"] = (int)data[0],
                ["sequence"] = (long)ReadBe32(data, 1),
                ["extra"] = (int)data[5],
                ["id"] = Convert.ToHexString(data, 6, 4).ToLowerInvariant(),
                // The task id as the pin wrote it, in `UUID.ToBytes` order, and
                // a check that those sixteen bytes are the prim's own.
                ["task_id"] = Convert.ToHexString(data, 10, 16).ToLowerInvariant(),
                ["task_id_is_part_uuid"] = UuidBytesMatch(partUuid, data, 10),
                ["serial"] = (short)(data[26] | data[27] << 8),
                ["name_len"] = nameLen,
                ["name"] = NormaliseTaskInventoryName(name, out bool random),
                ["name_random"] = random,
                ["name_repeats"] = repeats,
                // Everything but the name, which is the one range the recording
                // cannot fix: the rebuild names the file `UUID.Random()` (1671).
                ["head"] = Convert.ToHexString(data, 0, 29).ToLowerInvariant(),
                ["datagram_len"] = data.Length,
            };
        }

        #endregion

        #region Q897: the viewer's New Script on the same world

        /// The pin's own `HandleRezScript` (LLClientView.cs 10652-10686), which
        /// the packet table registers as asynchronous (8615) and
        /// `ProcessPacketMethod` queues on `m_asyncPacketProcess` (781-786) —
        /// the same queueing layer [`Request`] and [`RequestTaskInventory`] are
        /// invoked past, and which drops every job before `Start()`. The handler
        /// body, the agent and session test at 10659-10660, the
        /// `InventoryItemBase` it builds from the packet's `InventoryBlock`
        /// (10663-10683) and the `OnRezScript` raise at 10685 are the pin's;
        /// only the queueing is bypassed.
        static readonly MethodInfo HandleRezScript = Handler("HandleRezScript");

        /// `m_entityProps` (LLClientView.cs 339), the queue
        /// `SendObjectPropertiesReply` (6202-6205) enqueues on and
        /// [`PriorityQueue.Count`] (114-120) reads. `RezScript`'s last line
        /// (2584) sends properties only when the branch handed back a part, so
        /// this is the one witness of which arm `RezScript` took: the two cases
        /// that answer null leave it where it was.
        readonly FieldInfo entityProps = ViewField("m_entityProps");

        /// `m_scriptErrors` (`SceneObjectPartInventory.cs` 51), the store
        /// `CreateScriptInstance` writes a failure into (534-536 and 542)
        /// and `StoreScriptErrors` (726-745) drops on the floor unless the item
        /// was already in it. Recorded so "the pin stored a script error" is a
        /// reading and not an assumption.
        readonly FieldInfo scriptErrors = InvField("m_scriptErrors");

        static FieldInfo ViewField(string name) =>
            typeof(LLClientView).GetField(name, BindingFlags.NonPublic | BindingFlags.Instance)
            ?? throw new InvalidOperationException($"LLClientView has no field {name}");

        /// The agent the gate looks for, once [`PrepareRezScript`] has put one in
        /// the region.
        public ScenePresence Presence;

        /// The region's own permissions module, installed by
        /// [`PrepareRezScript`]. It is the pin's class and nothing here
        /// overrides one of its decisions.
        public ObservedPermissionsModule Permissions;

        /// The witness [`PrepareRezScript`] put on either side of the module's
        /// handler, with the readings of its last call.
        public CreateInventoryObserver Gate;

        /// The start callback [`PrepareRezScript`] subscribed, with the arguments
        /// of its last raise. Zero raises is the witness for the two cases that
        /// never reach `CreateScriptInstance`.
        public RezStartObserver Start;

        /// Wire the region for a rez, in the order the cases need.
        ///
        /// `Scene.SubscribeToClientInventoryEvents` (`Scene.cs` 3670-3690) is the
        /// pin's own wiring and its 3685 is `client.OnRezScript += RezScript`;
        /// without it the handler's raise at 10685 reaches nobody and
        /// [`RezScript`] would drive nothing.
        ///
        /// The agent then goes into the region through the pin's own test helper.
        /// `PermissionsModule.CanCreateObjectInventory` (`PermissionsModule.cs`
        /// 2445-2470) reads `GetScenePresence` at 2450 and answers false with
        /// nothing there. The viewer-bakes wiring adds no presence of its own —
        /// the view's `SceneAgent` (417) is an auto-property nothing here sets —
        /// so `PrepareRezScript` seats one below through
        /// `SceneHelpers.AddScenePresence`. A world without a presence would
        /// refuse every rez, so the allowed case could not be recorded at all.
        ///
        /// The region's own permissions module is then installed the way the pin
        /// installs one: `Initialise` over a config source, then `AddRegion`,
        /// whose 300 is the module's `CanCreateObjectInventory` subscription. An
        /// ini that sets nothing leaves every field at the value
        /// `Initialise` (142-176) declares: `m_bypassPermissions` false (158,
        /// `serverside_object_permissions` defaulting true, so 2448 does not
        /// answer ahead of 2450), the three administrator flags false (85-87,
        /// 157, 164-165) and `m_allowedScriptCreators` at `UserSet.All` (96), so
        /// the clause at 2463-2467 does not refuse. The scene the module lands in
        /// is `SceneHelpers.SetupScene`'s, which carries no permissions module of
        /// its own — it adds the `GodsModule` and the service connectors only
        /// (`SceneHelpers.cs` 159-162) — so this is the region's first, and the
        /// gate at `Scene.Inventory.cs` 2680 is the pin's and not the façade's
        /// empty-handler true at 1097.
        ///
        /// Two handlers of the oracle's own go on either side of the module's and
        /// decide nothing, because the façade's loop (`Scene.Permissions.cs`
        /// 1088-1097) returns on the first false: one in front counts the entries
        /// and reads the scene, one behind is reached only when every handler
        /// ahead of it — the module's among them — answered true. The order is
        /// what makes the two readings the module's answer and not a second
        /// opinion about it; see [`CreateInventoryObserver`].
        ///
        /// The test region's land channel holds one stub parcel owned by nobody
        /// (`TestLandChannel.SetupDefaultParcel`), and `CreateScriptInstance`
        /// asks `CanRunScript` at `SceneObjectPartInventory.cs` 486 before it
        /// looks at an asset, so the module's handler (1836-1877) would read that
        /// parcel, find the asker neither its owner nor an estate manager and
        /// refuse every script in the region with "no permission" at 487. These
        /// four cases are about the inventory door at 2680 and not about the
        /// parcel, so the stub is made the asker's own and 1866-1867 answers.
        /// [`RezStranger`]'s prim is never reached by that door — 2686 refuses it
        /// first — so the figure is the same on all four.
        ///
        /// The region's asset service then holds the grid's default script asset,
        /// which is what `CreateScriptInstance` takes at 533: with nothing under
        /// `Constants.DefaultScriptID` it stores an error and returns false at
        /// 542, so the start callback at 557-558 is never raised and the three
        /// figures `RezNewScript`'s 2732 passes cannot be recorded at all. The
        /// pin's own rig stores it by hand for the same reason
        /// (`LuaDefaultScriptTests.cs` 85-89) and this one stores the same asset
        /// with the same text. [`RezStartObserver`] goes on
        /// `Scene.EventManager.OnRezScript` (`EventManager.cs` 305, the delegate
        /// 304) below, which is what 557-558 raises.
        ///
        /// Still no script engine is loaded, so `running_script_count` stays 0 at
        /// 1878-1879 and `ResumeScripts` (2739) still returns at 2001-2003; what
        /// the asset buys is the callback and the active-script count at 561, not
        /// a running script.
        public void PrepareRezScript()
        {
            Scene.SubscribeToClientInventoryEvents(View);

            AgentCircuitData circuit = SceneHelpers.GenerateAgentData(Agent);
            circuit.SessionID = RezPresenceSession;
            circuit.SecureSessionID = RezPresenceSecureSession;
            Presence = SceneHelpers.AddScenePresence(Scene, circuit);

            Permissions = new ObservedPermissionsModule();
            Permissions.Initialise(new IniConfigSource());
            Gate = new CreateInventoryObserver(Scene, Permissions);

            // In front of the module: the loop below returns on the first false,
            // so a handler subscribed behind the module's would never run on the
            // cases the module refuses and `calls` would read 0 for them.
            Scene.Permissions.OnCreateObjectInventory += Gate.Record;

            Permissions.AddRegion(Scene);
            if (Scene.RequestModuleInterface<IPermissionsModule>() is not ObservedPermissionsModule observed
                || !ReferenceEquals(observed, Permissions))
                throw new InvalidOperationException("DefaultPermissionsModule did not register");

            // Behind the module: reached only when the module let the call
            // through, which is what `allowed` records.
            Scene.Permissions.OnCreateObjectInventory += Gate.NoteAllowed;

            IList<ILandObject> parcels = Scene.LandChannel.AllParcels();
            if (parcels.Count == 0)
                throw new InvalidOperationException("the test region holds no parcel");
            foreach (ILandObject parcel in parcels)
                parcel.LandData.OwnerID = Agent;

            // The pin's own rig, `LuaDefaultScriptTests.cs` 85-89: "the LSL
            // default is one of the grid's default assets; a test region has none
            // until it is stored".
            string stored = Scene.AssetService.Store(
                new AssetBase(
                    Constants.DefaultScriptID,
                    "Default script",
                    (sbyte)AssetType.LSLText,
                    UUID.Zero.ToString())
                {
                    Data = Constants.DefaultScriptData,
                });
            if (Scene.AssetService.Get(Constants.DefaultScriptID.ToString()) is null)
                throw new InvalidOperationException("the default script asset did not store: " + stored);

            Start = new RezStartObserver();
            Scene.EventManager.OnRezScript += Start.Observe;
        }

        /// The viewer's "New Script" in the Contents tab: one
        /// `RezScriptPacket` through the pin's own handler, and what the run left
        /// observable — whether the branch handed a part back, and the entity
        /// update `RezScript`'s last line enqueued for it.
        public JsonObject RezScript(UUID folder, string name, UUID owner, UUID creator)
        {
            var packet = new RezScriptPacket();
            // 10659-10660: the handler returns without raising anything unless
            // both ids are the view's own.
            packet.AgentData.AgentID = Agent;
            packet.AgentData.SessionID = Session;
            packet.AgentData.GroupID = UUID.Zero;

            // 2582's `localID`, and nothing else on this branch reads it.
            packet.UpdateBlock.ObjectLocalID = RezUnusedLocalId;
            packet.UpdateBlock.Enabled = true;

            // 2579: a zero ItemID is what selects `RezNewScript` over
            // `RezScriptFromAgentInventory`.
            packet.InventoryBlock.ItemID = UUID.Zero;
            packet.InventoryBlock.FolderID = folder;
            packet.InventoryBlock.CreatorID = creator;
            packet.InventoryBlock.OwnerID = owner;
            packet.InventoryBlock.GroupID = RezPacketGroup;
            packet.InventoryBlock.BaseMask = RezBaseMask;
            packet.InventoryBlock.OwnerMask = RezOwnerMask;
            packet.InventoryBlock.GroupMask = RezGroupMask;
            packet.InventoryBlock.EveryoneMask = RezEveryoneMask;
            packet.InventoryBlock.NextOwnerMask = RezNextOwnerMask;
            packet.InventoryBlock.GroupOwned = false;
            packet.InventoryBlock.TransactionID = RezTransaction;
            packet.InventoryBlock.Type = (sbyte)AssetType.LSLText;
            packet.InventoryBlock.InvType = (sbyte)InventoryType.LSL;
            // 2689 carries it into `GetDefaultScriptAsset` (2692), which leaves
            // zero alone: the subtype test at 2612-2614 asks for Luau only when
            // the low byte says so, so this is the plain LSL arm.
            packet.InventoryBlock.Flags = 0;
            packet.InventoryBlock.SaleType = 0;
            packet.InventoryBlock.SalePrice = 0;
            // `Util.FieldToString` (1659-1662 into 1680-1709) reads every byte
            // but the last at 1707, so the viewer's NUL-padded name field arrives
            // as the name and the zero-length description as the empty string
            // 1683 answers.
            packet.InventoryBlock.Name = Encoding.UTF8.GetBytes(name + "\0");
            packet.InventoryBlock.Description = Array.Empty<byte>();
            packet.InventoryBlock.CreationDate = (int)TiCreationDate;
            packet.InventoryBlock.CRC = 0;

            byte[] toBytes = packet.ToBytes();
            byte[] wire = CodedDatagram(toBytes);
            int before = EntityPropCount();
            HandleRezScript.Invoke(null, new object[] { View, packet });
            int after = EntityPropCount();
            return new JsonObject
            {
                ["op"] = "rez_script",
                // Every field the case wrote, so the replay builds the same
                // packet rather than guessing at one.
                ["folder"] = folder.ToString(),
                ["name"] = name,
                ["owner"] = owner.ToString(),
                ["creator"] = creator.ToString(),
                ["item_id"] = UUID.Zero.ToString(),
                ["group_id"] = RezPacketGroup.ToString(),
                ["base_mask"] = RezBaseMask,
                ["owner_mask"] = RezOwnerMask,
                ["group_mask"] = RezGroupMask,
                ["everyone_mask"] = RezEveryoneMask,
                ["next_owner_mask"] = RezNextOwnerMask,
                ["transaction_id"] = RezTransaction.ToString(),
                ["inv_type"] = (int)InventoryType.LSL,
                ["asset_type"] = (int)AssetType.LSLText,
                ["flags"] = 0u,
                ["creation_date"] = (long)TiCreationDate,
                ["local_id"] = (long)RezUnusedLocalId,
                // The datagram the C# stack puts on the wire for this packet, for
                // the reason the inventory cases carry theirs: a decode is then
                // checked against what the C# side wrote and not against what
                // Ferroan's own encoder wrote. The inventory packet is marked
                // `Unencoded` (message_template.msg 6436), so its `ToBytes()` is
                // already the datagram; `RezScript` is marked `Zerocoded` (6728),
                // so [`CodedDatagram`] codes it the way `SendPacketData` does and
                // `to_bytes_len` is the length the package wrote before that.
                ["to_bytes_len"] = toBytes.Length,
                ["wire"] = Convert.ToHexString(wire).ToLowerInvariant(),
                ["entity_props_before"] = before,
                ["entity_props_after"] = after,
                ["part_returned"] = after > before,
            };
        }

        /// The datagram a send of `packet.ToBytes()` puts on the wire.
        ///
        /// `RezScript` (304) is marked `Zerocoded` in the message template
        /// (message_template.msg 6728), so `ToBytes()` writes the template's flag
        /// byte and leaves the body in the plain field layout, and the two are not
        /// a pair a receiver can read: the pin's receive path zero-decodes
        /// whenever the flag is set (`LLUDPServer.cs` 1217-1223) and drops the
        /// packet when that decode fails (1227-1231), and Ferroan's `parse_packet`
        /// honours the same flag.
        ///
        /// So the body is coded here the way `SendPacketData` (763-794) codes it,
        /// with the pin's own `ZeroEncode` (711-750): the six header bytes are
        /// copied verbatim (713) and everything past them is run-length coded
        /// (718-747). Both of `SendPacketData`'s fallbacks are mirrored here, and
        /// both clear the flag and return the raw bytes — the coded form
        /// overflowing the buffer (786-793) and the coded form not being the
        /// shorter one (778-784) — so a recording cannot differ from a real send.
        /// The buffer is `PooledBufferSize` long (`OpenSimUDPBase.cs` 167), the
        /// length `GetNewUDPBuffer` (149-164) hands out. `data` is the array
        /// `ToBytes()` returned and nothing else holds it, so clearing its flag
        /// byte cannot reach the packet the handler is handed next.
        static byte[] CodedDatagram(byte[] data)
        {
            if ((data[0] & Helpers.MSG_ZEROCODED) == 0)
                return data;

            byte[] dest = new byte[OpenSimUDPBase.PooledBufferSize];
            int coded;
            try
            {
                coded = LLUDPServer.ZeroEncode(data, data.Length, dest);
            }
            catch (IndexOutOfRangeException)
            {
                // 786-793 takes the flag off below, as it does for a coded form
                // that is merely not the shorter one.
                coded = data.Length + 1;
            }

            if (coded > data.Length)
            {
                data[0] = (byte)(data[0] & ~Helpers.MSG_ZEROCODED);
                return data;
            }

            byte[] wire = new byte[coded];
            Array.Copy(dest, wire, coded);
            return wire;
        }

        /// [`PriorityQueue.Count`] of the view's entity-property queue, the figure
        /// 6204 enqueues on.
        public int EntityPropCount() =>
            (int)typeof(PriorityQueue).GetProperty("Count").GetValue(entityProps.GetValue(View))!;

        /// The prim's inventory after a step: every row it holds sorted by name, so
        /// the dictionary's enumeration order never rides the fixture, with the
        /// serial, the two script counts and the script-error store beside them.
        public JsonObject RezState()
        {
            List<TaskInventoryItem> rows = new(Prim.Inventory.GetInventoryItems());
            rows.Sort((a, b) => string.CompareOrdinal(a.Name, b.Name));

            var items = new JsonArray();
            foreach (TaskInventoryItem item in rows)
                items.Add(RezItemRecord(item));

            var errors = new List<JsonObject>();
            foreach (DictionaryEntry entry in (IDictionary)scriptErrors.GetValue(Prim.Inventory))
            {
                var messages = new JsonArray();
                foreach (object message in (IList)entry.Value)
                    messages.Add((string)message);
                errors.Add(new JsonObject
                {
                    ["item_id"] = entry.Key.ToString(),
                    ["messages"] = messages,
                });
            }
            errors.Sort((a, b) => string.CompareOrdinal((string)a["item_id"]!, (string)b["item_id"]!));
            var errorArray = new JsonArray();
            foreach (JsonObject error in errors)
                errorArray.Add(error);

            return new JsonObject
            {
                ["serial"] = InventorySerial(),
                ["item_count"] = rows.Count,
                // `ScriptCount` (1862-1870) is `m_scripts`, which
                // `AddInventoryItem` (1088-1092) fills for an LSL row: it counts
                // stored scripts and not running ones.
                ["script_count"] = Prim.Inventory.ScriptCount(),
                // `RunningScriptCount` (1875-1907) answers 0 at 1878-1879 with no
                // engine in the region, before it looks at a single item, which is
                // the figure that says no script ran.
                ["running_script_count"] = Prim.Inventory.RunningScriptCount(),
                // `CreateScriptInstance` sets this at 492, ahead of the asset
                // lookup at 533 and ahead of both exits behind it, so the flag
                // says the door was entered and nothing about how it ended.
                ["scripted_flag"] = (Prim.Flags & PrimFlags.Scripted) != 0,
                // `SceneObjectGroup.AddActiveScriptCount` (3062-3066) into
                // `SceneGraph.GetActiveScriptsCount` (899-902), the counter 561
                // raises. With the default asset stored the two cases that reach
                // `CreateScriptInstance` carry 1 and the two that stop at 2677 or
                // 2686 carry 0, which is the figure that says the success path
                // was or was not taken.
                ["active_scripts"] = Scene.SceneGraph.GetActiveScriptsCount(),
                // The two inputs the brief's question turns on, both read here so
                // the recording says which one the run had: the grid's default
                // script asset in the region's asset service, and the number of
                // script engines loaded. `Constants.DefaultScriptID` is
                // `2074003b-8d5f-40e5-8b20-581c1c50aedb` (`Constants.cs` 72-73),
                // and a test region holds none of it until something stores it —
                // `PrepareRezScript` stores it, as the pin's own Lua rig does
                // (`LuaDefaultScriptTests.cs` 85-89), so this reads true on all
                // four and the asset is not what stops any of them. The engine
                // count is 0 on all four and is what still keeps a script from
                // running.
                ["default_script_asset"] = Scene.AssetService.Get(Constants.DefaultScriptID.ToString()) is not null,
                ["script_engines"] = Scene.RequestModuleInterfaces<IScriptModule>().Length,
                ["script_errors"] = errorArray,
                ["item_ids_distinct"] = DistinctItemIds(rows),
                ["items"] = items,
            };
        }

        static bool DistinctItemIds(List<TaskInventoryItem> rows)
        {
            var seen = new HashSet<UUID>();
            foreach (TaskInventoryItem row in rows)
            {
                if (!seen.Add(row.ItemID))
                    return false;
            }
            return true;
        }

        /// One row as the pin stored it, with the two parent fields 1078-1079
        /// overwrite added and the one figure the recording cannot carry — the id
        /// `RezNewScript` drew at 2707 — substituted the way
        /// [`NormaliseTaskInventoryName`] substitutes the download file's random
        /// name. `UUID.Random()` is unseeded (two runs of one build draw
        /// different figures), so the drawn id is recorded as the nil uuid and
        /// `item_id_random` says the substitution happened; `item_ids_distinct`
        /// on the state is the figure that survives it, that the two rows of the
        /// name-taken case are two items and not one stored twice.
        public static JsonObject RezItemRecord(TaskInventoryItem item)
        {
            JsonObject row = ItemRecord(item);
            bool drawn = !RezFixedItemIds.Contains(item.ItemID);
            row["item_id"] = drawn ? UUID.Zero.ToString() : item.ItemID.ToString();
            row["item_id_random"] = drawn;
            row["item_id_is_part_uuid"] = item.ItemID.Equals(TiPrim);
            row["parent_id"] = item.ParentID.ToString();
            row["parent_part_id"] = item.ParentPartID.ToString();
            return row;
        }

        #endregion

        /// One resend sweep with the reading a heartbeat more than a timeout
        /// later would give (the Rust replay makes the arithmetic explicit).
        public void Tick(int aheadMs) => Module.transfersTimeTick((int)(Util.GetTimeStampMS() + aheadMs));

        public void Expire(int aheadMs) => Module.expireFiles((int)(Util.GetTimeStampMS() + aheadMs));

        /// The datagrams the outboxes hold, in slot then queue order. Every
        /// one went out on the task category (SendXferPacket's call passes
        /// isTaskInventory true, 424); a packet in any other slot is recorded
        /// with its own slot, which the replay compares.
        public JsonArray Drain()
        {
            var sent = new JsonArray();
            Array boxes = (Array)outboxes.GetValue(Client);
            for (int slot = 0; slot < boxes.Length; slot++)
            {
                var queue = (DoubleLocklessQueue<OutgoingPacket>)boxes.GetValue(slot);
                while (queue.Dequeue(out OutgoingPacket packet))
                {
                    byte[] data = new byte[packet.Buffer.DataLength];
                    Array.Copy(packet.Buffer.Data, data, data.Length);
                    sent.Add(PacketRecord(slot, packet.Category, data));
                }
            }
            return sent;
        }

        static JsonObject PacketRecord(int slot, ThrottleOutPacketType category, byte[] data)
        {
            // The pin's hand-built header (2991-2996, 3007-3033): flag 0 —
            // "Xfer control must provide reliabialty" — sequence 0, extra 0,
            // message 18; the xfer id little-endian at 7, the packet number at
            // 15, the two-byte length at 19 and, on the first packet, the
            // four-byte total at 21.
            uint packetNumber = ReadLe32(data, 15);
            int varlen = data[19] | data[20] << 8;
            bool first = (packetNumber & 0x7fff_ffffu) == 0;
            if (data.Length != 21 + varlen)
                throw new InvalidOperationException(
                    $"the datagram is {data.Length} bytes but declares {varlen}");
            if (first && varlen < 4)
                throw new InvalidOperationException("the first packet declares under its total");
            return new JsonObject
            {
                ["slot"] = slot,
                ["category"] = (int)category,
                ["flags"] = (int)data[0],
                ["sequence"] = (long)ReadBe32(data, 1),
                ["extra"] = (int)data[5],
                ["message"] = (int)data[6],
                ["xfer_id"] = (long)ReadLe64(data, 7),
                ["packet"] = (long)packetNumber,
                ["varlen"] = varlen,
                ["total_len"] = first ? JsonValue.Create((int)ReadLe32(data, 21)) : null,
                ["datagram"] = Convert.ToHexString(data).ToLowerInvariant(),
            };
        }

        /// The module's two dictionaries after a step: the files by name with
        /// their references and data lengths, the transfers by id with the
        /// walk state (320-331). Sorted, so the order the pin's dictionaries
        /// happen to enumerate in never rides the fixture; the two-transfer
        /// case uses ascending ids, where insertion order and the Rust side's
        /// sorted order agree.
        public JsonNode State()
        {
            var files = new JsonArray();
            var newFiles = (IDictionary)this.newFiles.GetValue(Module);
            var names = new List<string>();
            foreach (DictionaryEntry entry in newFiles)
                names.Add((string)entry.Key);
            names.Sort(StringComparer.Ordinal);
            foreach (string name in names)
            {
                object data = newFiles[name];
                Type type = data.GetType();
                int refs = (int)type.GetField("refsCount").GetValue(data);
                int length = ((byte[])type.GetField("Data").GetValue(data)).Length;
                files.Add(new JsonObject { ["name"] = name, ["refs"] = refs, ["data_len"] = length });
            }

            var live = new JsonArray();
            var table = (IDictionary)this.transfers.GetValue(Module);
            var ids = new List<ulong>();
            foreach (object key in table.Keys)
                ids.Add((ulong)key);
            ids.Sort();
            foreach (ulong id in ids)
            {
                var transfer = (XferModule.XferDownLoad)table[id];
                live.Add(new JsonObject
                {
                    ["id"] = (long)id,
                    ["file"] = transfer.FileName,
                    ["deleted"] = transfer.isDeleted,
                    ["last_ack"] = WalkInt(transfer, "lastAckPacket"),
                    ["last_sent"] = WalkInt(transfer, "lastSentPacket"),
                    ["retries"] = WalkInt(transfer, "retries"),
                    ["last_packet"] = WalkInt(transfer, "LastPacket"),
                    ["last_bytes"] = WalkInt(transfer, "lastBytes"),
                    ["burst"] = WalkInt(transfer, "burstSize"),
                });
            }
            return new JsonObject { ["files"] = files, ["transfers"] = live };
        }

        static int WalkInt(object transfer, string name)
        {
            if (!WalkFields.TryGetValue(name, out FieldInfo field))
            {
                field = transfer.GetType().GetField(name, BindingFlags.NonPublic | BindingFlags.Instance)
                    ?? throw new InvalidOperationException($"XferDownLoad has no field {name}");
                WalkFields[name] = field;
            }
            return (int)field.GetValue(transfer);
        }

        #region Q939: the asset transfer on the same world

        /// The pin's own "run the queued callback here" switch. Two things
        /// inside a transfer request leave the calling thread at the pin: the
        /// permissions check `HandleTransferRequest` spawns (10203-10207, whose
        /// comment is that "the permissions check can block this thread") and
        /// the `AssetReceived` callback `LocalAssetServiceConnector.Get` queues
        /// (243 for the cache arm and 263 for the service arm). Under
        /// `FireAndForgetMethod.None` both are invoked inline
        /// (`Util.cs` 3434-3440), so one `ProcessInPacket` call runs the whole
        /// request-to-answer path and [`DrainTransfers`] sees the answer with no
        /// polling and no sleep.
        ///
        /// The field is a process-wide static (`Util.cs` 194), so the guard puts
        /// it back the way it found it; the download and task-inventory cases
        /// never open one and run under the shipped default.
        public SyncGuard Synchronous() => new();

        public sealed class SyncGuard : IDisposable
        {
            readonly FireAndForgetMethod saved = Util.FireAndForgetMethod;

            public SyncGuard() => Util.FireAndForgetMethod = FireAndForgetMethod.None;

            public void Dispose() => Util.FireAndForgetMethod = saved;
        }

        /// The pin's own permissions facade, subscribed the way
        /// `PermissionsModule` subscribes it (`PermissionsModule.cs` 252 and 307-310,
        /// whose `OnBypassPermissions` handler answers the module's own
        /// `m_bypassPermissions`, false under the shipped
        /// `serverside_object_permissions = true` at 158).
        ///
        /// The test scene carries no permissions module at all — `SceneHelpers`
        /// adds only the `GodsModule` (`SceneHelpers.cs` 160-162) — and every
        /// reader the facade has answers **true** when nothing is subscribed
        /// (`Scene.Permissions.cs` 222-234, 644-701), so `BypassPermissions()`
        /// at 10200 is true and the gate is skipped. These five handlers are
        /// what stands in for the module; everything from the gate on is the
        /// pin's. A `null` leaves that one unsubscribed, which is the state
        /// [`TransferBypassInventoryItem`] records.
        public void PreparePermissions(
            bool bypass, bool? editScript, bool? editNotecard, bool? viewScript, bool? viewNotecard)
        {
            Scene.Permissions.OnBypassPermissions += () => bypass;
            if (editScript is bool script)
                Scene.Permissions.OnEditScript += (item, prim, user) => script;
            if (editNotecard is bool notecard)
                Scene.Permissions.OnEditNotecard += (item, prim, user) => notecard;
            if (viewScript is bool viewS)
                Scene.Permissions.OnViewScript += (item, prim, user) => viewS;
            if (viewNotecard is bool viewN)
                Scene.Permissions.OnViewNotecard += (item, prim, user) => viewN;
        }

        /// The pin's own `InventoryAccessModule`, registered so the agent branch
        /// at 10315-10327 reaches `CanGetAgentInventoryItem`
        /// (`InventoryAccessModule.cs` 1343-1389) instead of the `else { return; }`
        /// the bare test scene answers, because `SceneHelpers.SetupScene` adds no
        /// inventory-access module. `Initialise` needs the key at 76-91 to enable
        /// itself and `AddRegion` (107-117) is what registers the interface and
        /// sets `m_Scene`; both are the module's own, and nothing here replaces
        /// any of it.
        public void PrepareInventoryAccess()
        {
            IConfigSource config = new IniConfigSource();
            config.AddConfig("Modules");
            config.Configs["Modules"].Set("InventoryAccessModule", "BasicInventoryAccessModule");
            BasicInventoryAccessModule access = new BasicInventoryAccessModule();
            access.Initialise(config);
            access.AddRegion(Scene);
        }

        /// One item in the viewer's own inventory, through the scene's inventory
        /// service — the read `CanGetAgentInventoryItem` makes at 1345. The
        /// service is the pin's own: `SceneHelpers` registers
        /// `LocalInventoryServicesConnector` (`SceneHelpers.cs` 185-187), which
        /// implements `IInventoryService`, and `CreateUserInventory`
        /// (`XInventoryService.cs` 121-126, 146-160) needs no account, only the
        /// folder tree. The item's five permission fields carry
        /// [`XferFullPermissions`], the pin's own default, and its `ID` and
        /// `AssetID` are the two the gate compares (1379).
        public InventoryItemBase AddAgentItem(UUID itemId, UUID assetId, AssetType type, string name)
        {
            IInventoryService inventory = Scene.RequestModuleInterface<IInventoryService>()
                ?? throw new InvalidOperationException("the test scene registered no inventory service");
            inventory.CreateUserInventory(Agent);
            InventoryFolderBase root = inventory.GetRootFolder(Agent)
                ?? throw new InvalidOperationException("the inventory service answered no root folder");
            InventoryItemBase item = new()
            {
                ID = itemId,
                Owner = Agent,
                AssetID = assetId,
                Name = name,
                AssetType = (int)type,
                InvType = (int)InventoryTypeOf(type),
                Folder = root.ID,
                CreatorId = Agent.ToString(),
                GroupID = UUID.Zero,
                BasePermissions = XferFullPermissions,
                CurrentPermissions = XferFullPermissions,
                EveryOnePermissions = XferFullPermissions,
                GroupPermissions = XferFullPermissions,
                NextPermissions = XferFullPermissions,
                CreationDate = (int)TiCreationDate,
            };
            if (!inventory.AddItem(item))
                throw new InvalidOperationException($"the inventory service would not take {itemId}");
            return inventory.GetItem(Agent, itemId)
                ?? throw new InvalidOperationException($"{itemId} did not read back");
        }

        /// One item stored in the prim's inventory. `AddInventoryItem`
        /// (`SceneObjectPartInventory.cs` 1072-1108) sets `ParentID`,
        /// `ParentPartID`, `Name` and `GroupID` and bumps the serial; it does
        /// **not** set `OwnerID`, which `TaskInventoryItem` leaves at zero, so a
        /// case that reaches the `else` arm at 10268-10313 — whose third check is
        /// `tii.OwnerID != m_agentId` (10288) — sets the owner itself and the
        /// recording says it did.
        public TaskInventoryItem AddPrimItem(UUID itemId, UUID assetId, AssetType type, string name, UUID owner)
        {
            TaskInventoryItem item = new()
            {
                ItemID = itemId,
                AssetID = assetId,
                Name = name,
                Type = (int)type,
                InvType = (int)InventoryTypeOf(type),
                OwnerID = owner,
                LastOwnerID = owner,
                CreatorID = owner,
                CreationDate = TiCreationDate,
            };
            Prim.Inventory.AddInventoryItem(item, true);
            return item;
        }

        /// The item as the pin stored it, on the four fields the gate reads and
        /// the four `AddInventoryItem` set.
        public static JsonObject PrimItemRecord(TaskInventoryItem item) => new()
        {
            ["item_id"] = item.ItemID.ToString(),
            ["asset_id"] = item.AssetID.ToString(),
            ["name"] = item.Name,
            ["type"] = item.Type,
            ["inv_type"] = item.InvType,
            ["owner_id"] = item.OwnerID.ToString(),
            ["current_permissions"] = item.CurrentPermissions,
            ["group_id"] = item.GroupID.ToString(),
        };

        /// The viewer's `TransferRequest` (153) through `ProcessInPacket`.
        /// `HandleTransferRequest` is registered `false` at 8520, so the pin
        /// dispatches it synchronously and no reflection is needed — unlike the
        /// two xfer handlers and `HandleRequestTaskInventory`, which the client
        /// queues on its JobEngine.
        ///
        /// `zerocode` selects the header bit the template's `Zerocoded` column
        /// gives the message (3454). `ToBytes` does not compress, so the bit and
        /// an uncompressed body are what OpenMetaverse writes and [`WireForm`] is
        /// what turns that into the datagram a sender puts on the socket.
        public byte[] TransferRequest(
            UUID transferId, int channelType, int sourceType, byte[] parameters, bool zerocode)
        {
            var packet = new TransferRequestPacket();
            packet.TransferInfo.TransferID = transferId;
            packet.TransferInfo.ChannelType = channelType;
            packet.TransferInfo.SourceType = sourceType;
            packet.TransferInfo.Priority = 1.0f;
            packet.TransferInfo.Params = parameters;
            packet.Header.Zerocoded = zerocode;
            byte[] wire = WireForm(packet.ToBytes());
            View.ProcessInPacket(packet);
            return wire;
        }

        /// The viewer's `TransferAbort` (155). `HandleTransferAbort`
        /// (11586-11588) is registered `false` at 8530 and its body is empty, so
        /// this records that: [`DrainTransfers`] after it is empty.
        public byte[] TransferAbort(UUID transferId, int channelType, bool zerocode)
        {
            var packet = new TransferAbortPacket();
            packet.TransferInfo.TransferID = transferId;
            packet.TransferInfo.ChannelType = channelType;
            packet.Header.Zerocoded = zerocode;
            byte[] wire = WireForm(packet.ToBytes());
            View.ProcessInPacket(packet);
            return wire;
        }

        /// The datagrams a transfer request put on the wire, in the order the pin
        /// sent them.
        ///
        /// [`Drain`] is the download machine's and its layout check (792-796)
        /// would reject every one of these, so the transfer drain is its own —
        /// and it has to do one thing [`Drain`] need not: put the packets through
        /// the encoder first. `SendAsset`, `SendAssetNotFound` end at `OutPacket`
        /// (3758, 3802, 3820), which is `LLUDPServer.SendPacket` (687-709), and
        /// `TestLLUDPServer` overrides *that* to record the `Packet` and stop
        /// (Mock/TestLLUDPServer.cs 66-71) — written for the object-update tests,
        /// where the packet is the observation. The download cases never reach
        /// it: `SendXferPacket` builds its own datagram and ends at the
        /// three-argument `SendUDPPacket` (912-922), which the test server does
        /// not override. Without this step every transfer case records nothing at
        /// all, which is what the first run of this drain did.
        ///
        /// So each recorded packet is run through the pin's own public
        /// `SendPacketData` (763-835), the step `SendPacket` would have called:
        /// the zero encoding, the zerocode bit cleared when the encoding grows
        /// the packet or the encoder runs off the end, and the enqueue into
        /// `m_packetOutboxes` at `(int)category` (LLUDPClient.cs 156, 513-519).
        /// The datagram then comes back off that outbox, so what is recorded is
        /// the pin's bytes and not a transcription of them. The packet's own
        /// `ToBytes()` is kept beside it because the field readings are taken at
        /// the offsets an *unencoded* header puts them at, and the encoded form's
        /// offsets move with every zero run the encoder wrote.
        ///
        /// The two are paired by order within one category, which is exact: the
        /// flush enqueues in recorded order and the outbox is first in first out.
        /// A count that does not match throws, because a silent mispairing would
        /// read one packet's fields off another's datagram.
        ///
        /// `SendPacket`'s `PacketPool.Instance.ReturnPacket` (708) is not
        /// repeated. The pin hands these two packet types back to a pool it never
        /// took them from — `SendAsset` builds both with `new` (3740, 3762) — and
        /// returning them would put a mutated instance where a later case's
        /// `GetPacket` could pick it up.
        public JsonArray DrainTransfers()
        {
            var sent = new JsonArray();
            List<Packet> packets = Udp.PacketsSent;
            List<ThrottleOutPacketType> categories = Udp.CategoriesSent;
            if (packets.Count != categories.Count)
                throw new InvalidOperationException(
                    "the test server recorded a packet with no category beside it");

            // Acks would arrive through SendAckImmediate into the same two lists
            // with the category Unknown (Mock/TestLLUDPServer.cs 62-66); this
            // drain never runs the outgoing handler and an ack carries no
            // transfer, so one is skipped rather than misfiled.
            var byCategory = new Dictionary<ThrottleOutPacketType, List<(Packet Packet, byte[] Plain)>>();
            for (int i = 0; i < packets.Count; i++)
            {
                Packet packet = packets[i];
                if (packet.Type == PacketType.PacketAck)
                    continue;
                if (!byCategory.TryGetValue(categories[i], out List<(Packet Packet, byte[] Plain)> queued))
                    byCategory[categories[i]] = queued = new List<(Packet, byte[])>();
                queued.Add((packet, packet.ToBytes()));
            }
            packets.Clear();
            categories.Clear();

            Array boxes = (Array)outboxes.GetValue(Client);
            foreach ((ThrottleOutPacketType category, List<(Packet Packet, byte[] Plain)> queued) in byCategory)
            {
                int slot = (int)category;
                var queue = (DoubleLocklessQueue<OutgoingPacket>)boxes.GetValue(slot);
                foreach ((Packet packet, byte[] plain) in queued)
                {
                    // A copy, because SendPacketData clears the zerocode bit on
                    // the array it is handed when the encoding grows the packet
                    // (786-789) and `plain` is read again below.
                    Udp.SendPacketData(Client, (byte[])plain.Clone(), packet.Type, category, null);
                }

                int seen = 0;
                while (queue.Dequeue(out OutgoingPacket outgoing))
                {
                    if (seen >= queued.Count)
                        throw new InvalidOperationException(
                            $"the {category} outbox holds more datagrams than this drain put into it");
                    byte[] data = new byte[outgoing.Buffer.DataLength];
                    Array.Copy(outgoing.Buffer.Data, data, data.Length);
                    sent.Add(TransferRecord(slot, category, queued[seen].Plain, data));
                    seen++;
                }
                if (seen != queued.Count)
                    throw new InvalidOperationException(
                        $"the pin's encoder queued {queued.Count} {category} datagrams and the outbox gave back {seen}");
            }
            return sent;
        }

        /// One packet the pin sent, read two ways: the fields off the packet's own
        /// serialisation and the whole datagram off the outbox beside them, so a
        /// disagreement between the two shows as both rather than as one figure
        /// that cannot be checked.
        ///
        /// The header is ten bytes on a `Low` message — flags, a four-byte
        /// sequence, one extra byte and the four-byte id `FF FF hi lo` — and the
        /// body starts at ten. `TransferPacket` is a `High` message, whose id is a
        /// single byte, so its body starts at seven. The message number is read by
        /// that rule and not by `PacketPool.GetType` (PacketPool.cs 145-172),
        /// whose zero-coded arm (155-158) recovers a `Low` id's low byte from
        /// position 10 to undo a one-byte zero run the encoder wrote over the id;
        /// that arm is correct for exactly the runs of one.
        ///
        /// The fields are read off `plain` and not off the datagram because the
        /// datagram is zero-encoded: every run of zeros from byte six on has been
        /// replaced by a two-byte run marker, so the body's offset moves with the
        /// data. `SendPacketData` clears the zerocode bit on the array it is given
        /// when the encoding grows the packet (786-789), which is why the caller
        /// hands it a copy — `flags` below is what the packet said and `wire_flags`
        /// what went out, and the two differing is the encoding having refused.
        static JsonObject TransferRecord(
            int slot, ThrottleOutPacketType category, byte[] plain, byte[] datagram)
        {
            int idLen = plain[6] == 0xFF ? (plain[7] == 0xFF ? 4 : 2) : 1;
            ushort id = plain[6] == 0xFF
                ? (plain[7] == 0xFF ? (ushort)((plain[8] << 8) | plain[9]) : (ushort)plain[7])
                : plain[6];
            string kind = id switch
            {
                154 => "transfer_info",
                17 => "transfer_packet",
                155 => "transfer_abort",
                _ => "other",
            };
            var record = new JsonObject
            {
                ["slot"] = slot,
                ["category"] = (int)category,
                ["flags"] = (int)plain[0],
                ["wire_flags"] = (int)datagram[0],
                ["sequence"] = (long)ReadBe32(plain, 1),
                ["extra"] = (int)plain[5],
                ["id"] = Convert.ToHexString(plain, 6, idLen).ToLowerInvariant(),
                ["message"] = (int)id,
                ["kind"] = kind,
                ["plain_len"] = plain.Length,
                ["datagram_len"] = datagram.Length,
                ["datagram"] = Convert.ToHexString(datagram).ToLowerInvariant(),
            };
            int at = 6 + idLen;
            if (kind == "transfer_info")
            {
                // SendAsset (3740-3758) and SendAssetNotFound (3810-3821): the
                // transfer id, the channel, the target, the status, the size,
                // then the parameters — the request's own block on the two
                // inventory arms and a fresh twenty bytes on the asset arm.
                record["transfer_id"] = Convert.ToHexString(plain, at, 16).ToLowerInvariant();
                record["channel_type"] = (int)ReadLe32(plain, at + 16);
                record["target_type"] = (int)ReadLe32(plain, at + 20);
                record["status"] = ReadLe32Signed(plain, at + 24);
                record["size"] = (int)ReadLe32(plain, at + 28);
                int len = plain[at + 32] | plain[at + 33] << 8;
                record["params_len"] = len;
                record["params"] = Convert.ToHexString(plain, at + 34, len).ToLowerInvariant();
                record["body_len"] = at + 34 + len;
                // The declared length has to account for the whole packet. A wrong
                // offset above reads some other field as the length and this is
                // where it shows, rather than as hex that merely looks plausible.
                if (record["body_len"]!.GetValue<int>() != plain.Length)
                    throw new InvalidOperationException(
                        $"the transfer_info body accounts for {record["body_len"]} of {plain.Length} bytes");
            }
            else if (kind == "transfer_packet")
            {
                // SendAsset's two arms (3760-3807): the transfer id, the channel,
                // the packet number, the status — 0 while more come and 1 on the
                // last — then the chunk.
                record["transfer_id"] = Convert.ToHexString(plain, at, 16).ToLowerInvariant();
                record["channel_type"] = (int)ReadLe32(plain, at + 16);
                record["packet"] = (long)ReadLe32(plain, at + 20);
                record["status"] = (int)ReadLe32(plain, at + 24);
                int len = plain[at + 28] | plain[at + 29] << 8;
                record["data_len"] = len;
                record["data"] = Convert.ToHexString(plain, at + 30, len).ToLowerInvariant();
                record["body_len"] = at + 30 + len;
                if (record["body_len"]!.GetValue<int>() != plain.Length)
                    throw new InvalidOperationException(
                        $"the transfer_packet body accounts for {record["body_len"]} of {plain.Length} bytes");
            }
            else
            {
                // TransferAbort carries two fields and nothing else (3494-3507);
                // an `other` is whatever else the refusal put on the wire — an
                // `AgentAlertMessage` from `CanGetAgentInventoryItem`'s two
                // refusals (1366, 1374) — and is recorded whole.
                record["body"] = Convert.ToHexString(plain, at, plain.Length - at).ToLowerInvariant();
            }
            return record;
        }

        /// `SendPacketData`'s zerocode step (766-792) applied to bytes
        /// OpenMetaverse already serialised: encode with the pin's own
        /// `ZeroEncode` (711-750) into a buffer the size the server hands it,
        /// keep the result only while it does not grow, and clear the header's
        /// zerocode bit when it does or when the encoder runs off the end. The
        /// rule is transcribed because the viewer's side of the wire has no
        /// server here to run it; the encoder itself is the pin's.
        static byte[] WireForm(byte[] plain)
        {
            if ((plain[0] & 0x80) == 0)
                return plain;
            byte[] dest = new byte[plain.Length + 64];
            int encoded;
            try
            {
                encoded = LLUDPServer.ZeroEncode(plain, plain.Length, dest);
            }
            catch (IndexOutOfRangeException)
            {
                encoded = -1;
            }
            if (encoded > 0 && encoded <= plain.Length)
            {
                byte[] wire = new byte[encoded];
                Array.Copy(dest, wire, encoded);
                return wire;
            }
            byte[] bare = (byte[])plain.Clone();
            bare[0] &= 0x7F;
            return bare;
        }

        #endregion
    }

    static uint ReadLe32(byte[] data, int offset) =>
        data[offset] | (uint)(data[offset + 1] << 8) | (uint)(data[offset + 2] << 16) | (uint)(data[offset + 3] << 24);

    static int ReadLe32Signed(byte[] data, int offset) =>
        (int)((uint)(data[offset] | (uint)(data[offset + 1] << 8) | (uint)(data[offset + 2] << 16) |
                  (uint)(data[offset + 3] << 24)));

    static uint ReadBe32(byte[] data, int offset) =>
        (uint)(data[offset] << 24 | data[offset + 1] << 16 | data[offset + 2] << 8 | data[offset + 3]);

    static ulong ReadLe64(byte[] data, int offset)
    {
        ulong value = data[offset];
        for (int i = 1; i < 8; i++)
            value |= (ulong)data[offset + i] << (8 * i);
        return value;
    }

    /// The nil UUID, which stands in for the random one a rebuild's file name
    /// carries (`SceneObjectPartInventory.cs` 1671). The name is the one range
    /// of a recording that cannot be fixed — `UUID.Random()` there,
    /// `Uuid::new_v4()` here — so the fixture carries the shape and says the
    /// UUID was random, and the replay compares the name's length, its prefix
    /// and suffix, and — through `name_repeats` — that the cached path
    /// re-registers under the name the first request chose.
    const string NilUuid = "00000000-0000-0000-0000-000000000000";
    const string FileNamePrefix = "inventory_";
    const string FileNameSuffix = ".tmp";

    /// `inventory_<uuid>.tmp` normalised, and whether it had to be. A name that
    /// is not that shape — the empty name of the two "no inventory" answers, or
    /// a name cut at 255 bytes — is recorded as it is.
    ///
    /// The terminator `Utils.StringToBytes` appends is kept on both sides of the
    /// normalisation, because the two callers carry different forms of the same
    /// name: [`World.TaskInventoryState`] reads the `m_inventoryFileName` *string*
    /// field (1671), which has none, while [`World.ReplyRecord`] reads the packet's
    /// name, which is `m_inventoryFileNameBytes` (1672) and does. Stripping it to
    /// test the shape and putting it back keeps `name_len` and `name` agreeing.
    static string NormaliseTaskInventoryName(string name, out bool random)
    {
        random = false;
        if (name is null)
            return string.Empty;
        int end = name.Length;
        while (end > 0 && name[end - 1] == '\0')
            end--;
        string bare = name[..end];
        string terminator = name[end..];
        if (!bare.StartsWith(FileNamePrefix)
            || !bare.EndsWith(FileNameSuffix)
            || bare.Length != FileNamePrefix.Length + 36 + FileNameSuffix.Length)
        {
            return name;
        }
        string middle = bare.Substring(
            FileNamePrefix.Length, bare.Length - FileNamePrefix.Length - FileNameSuffix.Length);
        if (!UUID.TryParse(middle, out _))
            return name;
        random = true;
        return FileNamePrefix + NilUuid + FileNameSuffix + terminator;
    }

    /// Whether `uuid.ToBytes` — the call 2979 makes — wrote these sixteen bytes
    /// at `offset`. The wire order is the package's own and this is what ties
    /// the recorded bytes to the prim they name.
    static bool UuidBytesMatch(UUID uuid, byte[] data, int offset)
    {
        byte[] probe = new byte[16];
        uuid.ToBytes(probe, 0);
        for (int i = 0; i < 16; i++)
        {
            if (probe[i] != data[offset + i])
                return false;
        }
        return true;
    }

    #endregion

    #region Steps and cases

    static byte[] Pattern(int modulus, int bytes)
    {
        var data = new byte[bytes];
        for (int i = 0; i < bytes; i++)
            data[i] = (byte)(i % modulus);
        return data;
    }

    static void Finish(World world, JsonObject step)
    {
        step["sent"] = world.Drain();
        step["state"] = world.State();
    }

    /// An `add` step carries its own file spec — name, bytes and pattern — so
    /// the replay builds the same buffer; a case that registers a name twice
    /// (the replacement and the two-reference cases) says so in its steps.
    static JsonObject AddStep(World world, string file, int bytes, int modulus)
    {
        byte[] data = Pattern(modulus, bytes);
        bool returned = world.Add(file, data);
        var step = new JsonObject
        {
            ["op"] = "add",
            ["file"] = file,
            ["bytes"] = bytes,
            ["pattern"] = $"mod{modulus}",
            ["returned"] = returned,
        };
        Finish(world, step);
        return step;
    }

    static JsonObject RequestStep(World world, ulong id, string file)
    {
        var step = new JsonObject { ["op"] = "request", ["id"] = (long)id, ["file"] = file };
        world.Request(id, file);
        Finish(world, step);
        return step;
    }

    static JsonObject ConfirmStep(World world, ulong id, uint packet)
    {
        var step = new JsonObject { ["op"] = "confirm", ["id"] = (long)id, ["packet"] = (long)packet };
        world.Confirm(id, packet);
        Finish(world, step);
        return step;
    }

    static JsonObject AbortStep(World world, ulong id)
    {
        var step = new JsonObject { ["op"] = "abort", ["id"] = (long)id };
        world.Abort(id);
        Finish(world, step);
        return step;
    }

    static JsonObject TickStep(World world, int aheadMs)
    {
        var step = new JsonObject { ["op"] = "tick", ["ahead_ms"] = aheadMs };
        world.Tick(aheadMs);
        Finish(world, step);
        return step;
    }

    static JsonObject ExpireStep(World world, int aheadMs)
    {
        var step = new JsonObject { ["op"] = "expire", ["ahead_ms"] = aheadMs };
        world.Expire(aheadMs);
        Finish(world, step);
        return step;
    }

    /// The case's own document: the readings the replay repeats (the effective
    /// drip and ping) and the steps with what each one sent and left behind.
    static JsonObject Case(string name, string why, World world, JsonArray steps) =>
        new()
        {
            ["name"] = name,
            ["why"] = why,
            ["drip"] = world.Drip(),
            ["ping_set"] = world.Client.m_pingMS,
            ["ping"] = world.Ping(),
            ["steps"] = steps,
        };

    static JsonObject StopAndWaitWalk()
    {
        using World world = World.Open();
        var steps = new JsonArray
        {
            AddStep(world, "walk", 2500, 251),
            RequestStep(world, 100, "walk"),
            ConfirmStep(world, 100, 0),
            ConfirmStep(world, 100, 1),
            ConfirmStep(world, 100, 2 | LastPacketBit),
            ConfirmStep(world, 100, 2 | LastPacketBit),
            ConfirmStep(world, 100, 2 | LastPacketBit),
        };
        return Case(
            "stop_and_wait_walk",
            "The default readings (task drip 18500, ThrottleRates.cs 49; ping 20, LLUDPClient.cs 243) size the burst to zero (269-273), so StartSend (365-393) sends packet 0 and each ack sends the next (434-455); the last packet carries the high bit (413-421); the first ack of it advances the walk and the SendPacket past the end finds nothing to send (408-409), the repeat ack completes (444-448), and a third finds no transfer (290-298).",
            world,
            steps);
    }

    static JsonObject EmptyFile()
    {
        using World world = World.Open();
        var steps = new JsonArray
        {
            AddStep(world, "void", 0, 251),
            RequestStep(world, 101, "void"),
            ConfirmStep(world, 101, 0),
            ConfirmStep(world, 101, 0),
        };
        return Case(
            "empty_file",
            "A zero-length file: StartSend sets LastPacket 0, lastBytes 0 and a burst of zero (369-374), so the one packet carries pktid 0x80000000; SendXferPacket adds the four total-length bytes to the declared length on the first packet (LLClientView.cs 3011-3012), so the varlen is 4, the four zero total bytes sit at 21 and the datagram is 25 bytes (3023-3028, 3036) — the zero-varlen branch (3016-3020) needs a non-first zero-length packet, which SendPacket (406-427) never produces; the first ack advances past the last packet and sends nothing, the repeat ack completes.",
            world,
            steps);
    }

    static JsonObject ExactMultiple()
    {
        using World world = World.Open();
        var steps = new JsonArray
        {
            AddStep(world, "block", 1000, 251),
            RequestStep(world, 102, "block"),
            ConfirmStep(world, 102, 0),
            ConfirmStep(world, 102, 0),
        };
        return Case(
            "exact_multiple",
            "A file of exactly one payload: the remainder zero becomes a whole payload and the last packet number steps back (377-383), so the single packet carries the high bit and the full 1000 bytes, and there is no empty trailing packet.",
            world,
            steps);
    }

    static JsonObject CappedBurst()
    {
        using World world = World.Open();
        world.SetPing(2000);
        var steps = new JsonArray
        {
            AddStep(world, "wall", 34000, 251),
            RequestStep(world, 103, "wall"),
            ConfirmStep(world, 103, 0),
        };
        return Case(
            "capped_burst",
            "ping 2000 with the default drip: (18500 >> 10) * 2000 >> 10 is 35, capped to 32 (269-273), so the start sends packets 0..32 and ack 0 sends packet 33, the last of the 34-packet file.",
            world,
            steps);
    }

    static JsonObject SixPacketBurst()
    {
        using World world = World.Open();
        world.SetDrip(65536);
        world.SetPing(100);
        var steps = new JsonArray
        {
            AddStep(world, "wall", 34000, 251),
            RequestStep(world, 104, "wall"),
            ConfirmStep(world, 104, 0),
        };
        return Case(
            "six_packet_burst",
            "task drip 65536 with ping 100: (65536 >> 10) * 100 >> 10 is 6 (269-273), so the start sends packets 0..6 and ack 0 sends packet 7.",
            world,
            steps);
    }

    static JsonObject PingHighClamp()
    {
        using World world = World.Open();
        world.SetDrip(4096);
        world.SetPing(5000);
        var steps = new JsonArray
        {
            AddStep(world, "wall", 34000, 251),
            RequestStep(world, 105, "wall"),
            ConfirmStep(world, 105, 0),
        };
        return Case(
            "ping_high_clamp",
            "m_pingMS 5000: PingTimeMS clamps to 2000 (LLUDPClient.cs 173-183), so the burst is (4096 >> 10) * 2000 >> 10 = 7 and the start sends packets 0..7; an unclamped 5000 would size 19 and send twenty packets, which the recording tells apart.",
            world,
            steps);
    }

    static JsonObject PingLowClamp()
    {
        using World world = World.Open();
        world.SetDrip(262144);
        world.SetPing(1);
        var steps = new JsonArray
        {
            AddStep(world, "wall", 34000, 251),
            RequestStep(world, 106, "wall"),
            ConfirmStep(world, 106, 0),
        };
        return Case(
            "ping_low_clamp",
            "m_pingMS 1: PingTimeMS floors to 10 (LLUDPClient.cs 173-183), so the burst is (262144 >> 10) * 10 >> 10 = 2 and the start sends packets 0..2; an unclamped 1 would size 0 and send one packet, which the recording tells apart.",
            world,
            steps);
    }

    static JsonObject DripBelowMtu()
    {
        using World world = World.Open();
        world.SetDrip(1000);
        world.SetPing(2000);
        var steps = new JsonArray
        {
            AddStep(world, "wall", 34000, 251),
            RequestStep(world, 107, "wall"),
            ConfirmStep(world, 107, 0),
        };
        return Case(
            "drip_below_mtu",
            "task drip 1000, below the LLUDPServer.MTU 1400 that ForceThrottleSetting (LLUDPClient.cs 765-769) would floor; the module reads the bucket's RequestedDripRate directly (771-777), so (1000 >> 10) is 0 and the burst is the one-packet floor even at ping 2000.",
            world,
            steps);
    }

    static JsonObject ResendToDrop()
    {
        using World world = World.Open();
        var steps = new JsonArray
        {
            AddStep(world, "walk", 2500, 251),
            RequestStep(world, 110, "walk"),
            TickStep(world, 20000),
            TickStep(world, 20000),
            TickStep(world, 20000),
            TickStep(world, 20000),
            TickStep(world, 20000),
            ConfirmStep(world, 110, 2 | LastPacketBit),
        };
        return Case(
            "resend_to_drop",
            "No acks: each transfersTimeTick (226-250) runs checkTime (457-486) on a reading twenty seconds ahead, past the timeout of five ping times clamped to 1 s (464-468). The resend burst is the un-acked span lastSentPacket - lastAckPacket (476-477), SendBurst re-bases the deadline to the clock plus a second's slack (403), and the fifth expiry drops the transfer (++retries > 4, 470-473); the ack after the drop finds no transfer (290-298).",
            world,
            steps);
    }

    static JsonObject AbortMidWalk()
    {
        using World world = World.Open();
        var steps = new JsonArray
        {
            AddStep(world, "walk", 2500, 251),
            RequestStep(world, 120, "walk"),
            ConfirmStep(world, 120, 0),
            AbortStep(world, 120),
            ConfirmStep(world, 120, 1),
        };
        return Case(
            "abort_mid_walk",
            "AbortXfer (302-312) ends the transfer: done() nulls the data and the table loses it, so the ack that would have sent packet 1 finds no transfer (290-298).",
            world,
            steps);
    }

    static JsonObject DuplicateId()
    {
        using World world = World.Open();
        var steps = new JsonArray
        {
            AddStep(world, "shared", 2500, 251),
            AddStep(world, "shared", 2500, 251),
            RequestStep(world, 130, "shared"),
            RequestStep(world, 130, "shared"),
            RequestStep(world, 131, "shared"),
            RequestStep(world, 132, "shared"),
        };
        return Case(
            "duplicate_id",
            "AddNewFile under a held name increments refs and replaces the data (160-165); the first request starts the transfer and decrements (281, RemoveOrDecrementFile 213-224 removes at 1), the repeat request for the same id finds the transfer already there and does nothing (264-266), the second request starts and removes the file at refs 1, and a third request finds no name and warns (284-287).",
            world,
            steps);
    }

    static JsonObject UnknownName()
    {
        using World world = World.Open();
        var steps = new JsonArray
        {
            AddStep(world, "real", 10, 251),
            RequestStep(world, 140, "ghost"),
            RequestStep(world, 141, "real"),
        };
        return Case(
            "unknown_name",
            "RequestXfer for a name the module holds no file for warns and starts nothing (284-287); the registered file is untouched, so a later request for it still walks.",
            world,
            steps);
    }

    static JsonObject StaleAckWalk()
    {
        using World world = World.Open();
        var steps = new JsonArray
        {
            AddStep(world, "walk", 2500, 251),
            RequestStep(world, 150, "walk"),
            ConfirmStep(world, 150, 0),
            ConfirmStep(world, 150, 0),
            ConfirmStep(world, 150, 0),
        };
        return Case(
            "stale_ack_walk",
            "An ack that neither advances lastAckPacket nor matches LastPacket falls through to SendPacket(lastSentPacket + 1) (441-453): the stale ack 0 still sends the next unsent packet, and the third stale ack finds the clamp past the end (408-409).",
            world,
            steps);
    }

    static JsonObject AckPastLastStalls()
    {
        using World world = World.Open();
        var steps = new JsonArray
        {
            AddStep(world, "walk", 2500, 251),
            RequestStep(world, 160, "walk"),
            ConfirmStep(world, 160, 5),
            ConfirmStep(world, 160, 5),
            ConfirmStep(world, 160, 5),
            ConfirmStep(world, 160, 5),
            AbortStep(world, 160),
        };
        return Case(
            "ack_past_last_stalls",
            "An ack above LastPacket sets lastAckPacket past the last packet, so the == LastPacket completion (444) never matches and the walk stalls: the third ack sends nothing past the end and the fourth sends nothing at all. Only AbortXfer (302-312) ends it — a viewer bug the port reproduces, recorded in docs/found/Q735.md.",
            world,
            steps);
    }

    static JsonObject ReplacementData()
    {
        using World world = World.Open();
        var steps = new JsonArray
        {
            AddStep(world, "terrain-ish", 2500, 251),
            AddStep(world, "terrain-ish", 3000, 199),
            RequestStep(world, 170, "terrain-ish"),
            ConfirmStep(world, 170, 0),
            ConfirmStep(world, 170, 1),
            ConfirmStep(world, 170, 2 | LastPacketBit),
            ConfirmStep(world, 170, 2 | LastPacketBit),
        };
        return Case(
            "replacement_data",
            "AddNewFile under a held name replaces the data and refreshes refs (160-165), so the walk carries the replacement's 3000 bytes — three packets, the last a whole payload — under the name the first registration took.",
            world,
            steps);
    }

    static JsonObject TwoTransfersResend()
    {
        using World world = World.Open();
        var steps = new JsonArray
        {
            AddStep(world, "a", 2500, 251),
            AddStep(world, "b", 1000, 199),
            RequestStep(world, 100, "a"),
            RequestStep(world, 200, "b"),
            TickStep(world, 20000),
        };
        return Case(
            "two_transfers_resend",
            "Two live transfers under one sweep: transfersTimeTick snapshots the table and runs checkTime on each (229-247); with no acks each resend burst is the un-acked span clamped to the last packet (476-477, 397-401), so the three-packet transfer re-sends packets 0 and 1 and the one-packet transfer re-sends packet 0 alone, in table order — ascending ids, where insertion order and the Rust side's sorted order agree.",
            world,
            steps);
    }

    static JsonObject ExpirySweepRefsSurvive()
    {
        using World world = World.Open();
        var steps = new JsonArray
        {
            AddStep(world, "old", 2500, 251),
            AddStep(world, "old", 2500, 251),
            ExpireStep(world, 400000),
            RequestStep(world, 180, "old"),
        };
        return Case(
            "expiry_sweep_refs_survive",
            "expireFiles (179-197) removes only files whose refsCount is 0 and whose age passes 120 s. A live file with refs 2 survives a four-hundred-second sweep, and the request that follows leaves refs 1 — refs never reach 0 through the module's own API, because RemoveOrDecrementFile removes at 1 (213-224), so the refs-0 branch is unreachable from the caller's side; the unit tests carry the gate arithmetic.",
            world,
            steps);
    }

    #endregion

    #region The task inventory (Q856)

    /// One step: the viewer's request through `HandleRequestTaskInventory`
    /// (10592-10596), then the reply datagram it produced and the part's five
    /// file-cache fields with the download engine's content beside them.
    static JsonObject TaskInventoryStep(World world)
    {
        uint localId = world.Prim.LocalId;
        byte[] wire = world.RequestTaskInventory(localId);
        var step = new JsonObject
        {
            ["op"] = "task_inventory",
            ["local_id"] = (long)localId,
            // The bytes OpenMetaverse serialises for the viewer's request. The
            // replay's decode test reads them into `parse_packet` whole, so the
            // inbound direction is checked against what the C# package wrote and
            // not against what Ferroan's own encoder wrote.
            ["request"] = Convert.ToHexString(wire).ToLowerInvariant(),
        };
        step["reply"] = world.DrainReplies();
        step["state"] = world.TaskInventoryState();
        return step;
    }

    /// The stored notecard, with the creation date the case fixes. The helper
    /// leaves it at zero and `AddInventoryItem` has already stored the item by
    /// the time it returns, so the field is written on the same object the
    /// dictionary holds.
    static TaskInventoryItem AddCard(World world, string name)
    {
        TaskInventoryItem card = TaskInventoryHelpers.AddNotecard(
            world.Scene.AssetService, world.Prim, name, TiCardItem, TiCardAsset, "the text of the card");
        card.CreationDate = TiCreationDate;
        return card;
    }

    /// The stored script, with the flags and the creation date the case fixes.
    static TaskInventoryItem AddScriptItem(World world, string name, uint flags)
    {
        TaskInventoryItem script = TaskInventoryHelpers.AddScript(
            world.Scene.AssetService,
            world.Prim,
            TiScriptItem,
            TiScriptAsset,
            name,
            "default { state_entry() { llSay(0, \"Hello World\"); } }");
        script.Flags = flags;
        script.CreationDate = TiCreationDate;
        return script;
    }

    /// The case's own document: the stored prim and its items in the order the
    /// case added them, the gate's two readings as the pin takes them, and the
    /// steps with what each one sent and left behind.
    static JsonObject TaskInventoryCase(
        World world, string name, string why, JsonArray items, JsonArray steps) =>
        new()
        {
            ["name"] = name,
            ["why"] = why,
            ["prim"] = new JsonObject
            {
                ["uuid"] = world.Prim.UUID.ToString(),
                ["local_id"] = (long)world.Prim.LocalId,
                // `m_inventorySerial` (62), the one input of the part 1529 and
                // 1543-1547 read. It is recorded because the reply's serial is
                // the shadow it writes and not the prim's own: a case whose
                // items were added through the helpers carries 1 and a case
                // with none carries 0, and the replay needs the input rather
                // than a guess at it.
                ["inventory_serial"] = (long)world.InventorySerial(),
                ["items"] = items,
            },
            ["gate"] = world.TaskInventoryGate(),
            ["steps"] = steps,
        };

    static JsonObject TaskInventoryNoItems()
    {
        using World world = World.Open();
        world.PrepareTaskInventory(false);
        world.AddPrim(Agent, "empty box");
        return TaskInventoryCase(
            world,
            "task_inventory_no_items",
            "A prim with nothing stored in it. `m_inventorySerial` is still 0, so `RequestInventoryFile` answers at 1529-1534 with `SendTaskInventory(part, 0, empty)` and returns before it reads the gate at 1556-1567 or the cache at 1543-1570: the reply is the 29-byte datagram with a zero name length, nothing is registered with the download engine, and the part's five cache fields stay at their defaults. The gate readings are recorded because the case reads them the way 1556 and 1564 read them, but this path never reaches them.",
            new JsonArray(),
            new JsonArray { TaskInventoryStep(world) });
    }

    static JsonObject TaskInventoryNotecard()
    {
        using World world = World.Open();
        world.PrepareTaskInventory(false);
        world.AddPrim(Agent, "notecard box");
        TaskInventoryItem card = AddCard(world, "notes");
        var items = new JsonArray { World.ItemRecord(card) };
        return TaskInventoryCase(
            world,
            "task_inventory_notecard",
            "One notecard, asked for twice. The first request has nothing to answer from — `m_inventoryFileData` is empty, so 1551-1552 makes `changed` true — builds the text at 1582-1663 and registers it under a fresh `inventory_<uuid>.tmp` name (1671-1673), sending the serial 1543-1547 last set. The gate at 1564 answers true, because the test scene carries no permissions module and the pin's own façade (`Scene.Permissions.cs` 512-524) therefore answers true for everyone, so `privilegedmask` is 1 (1565-1566) and the notecard's `CurrentPermissions & (Modify | Copy)` at 1627 is non-zero, which exposes its asset id. The second request finds the shadow serial, the cached bytes and the privileged mask all unchanged (1543-1570), takes the cached path at 1572-1578 and re-registers the *same* name — which raises its `refsCount` to 2 — under the serial it already sent.",
            items,
            new JsonArray { TaskInventoryStep(world), TaskInventoryStep(world) });
    }

    static JsonObject TaskInventoryScriptPlain()
    {
        using World world = World.Open();
        world.PrepareTaskInventory(false);
        world.AddPrim(Agent, "script box");
        TaskInventoryItem script = AddScriptItem(world, "plain", 0);
        var items = new JsonArray { World.ItemRecord(script) };
        return TaskInventoryCase(
            world,
            "task_inventory_script_plain",
            "An LSL script with no flags. `ScriptCompileTargets.ForViewer` (58) leaves zero on the `flags` line, `ViewerRuntime` (69) answers null through `FromFlags` (148-152), and 1648-1651 writes no metadata line at all — the one item type that can carry one is the one this item is, and it carries nothing to say. The asset-id switch takes the LSL arm (1628-1629), which asks that `CurrentPermissions` carry Modify *and* Copy; the helpers' `FULL_MASK_PERMISSIONS_GENERAL` default (TaskInventoryItem.cs 40, 119) does, so the asset id is exposed and `privilegedmask` is 1.",
            items,
            new JsonArray { TaskInventoryStep(world) });
    }

    static JsonObject TaskInventoryScriptLuau()
    {
        using World world = World.Open();
        world.PrepareTaskInventory(false);
        world.AddPrim(Agent, "luau box");
        TaskInventoryItem script = AddScriptItem(world, "luau", TiLslOnLuau | TiLuauSubtype);
        var items = new JsonArray { World.ItemRecord(script) };
        return TaskInventoryCase(
            world,
            "task_inventory_script_luau",
            "The same script carrying both the Lua subtype in the low byte and `ScriptCompileTargets.LslOnLuauFlag` (50). `ForViewer` (58) takes `RegionOnlyFlags` (75) — the LSL-on-Lua bit and `ScriptEngineChoices.Mask` (190) — out of what the `flags` line carries, so the line reads the subtype alone; `ViewerRuntime` (69) answers `luau` and 1648-1651 writes it as the one-line LLSD XML a viewer reads out of an item's metadata. Both region-only bits are gone from the line and neither is gone from the runtime the line names.",
            items,
            new JsonArray { TaskInventoryStep(world) });
    }

    static JsonObject TaskInventoryDenyAssets()
    {
        using World world = World.Open();
        world.PrepareTaskInventory(true);
        world.AddPrim(Agent, "notecard box");
        TaskInventoryItem card = AddCard(world, "notes");
        var items = new JsonArray { World.ItemRecord(card) };
        return TaskInventoryCase(
            world,
            "task_inventory_deny_assets",
            "The same notecard in the same prim, with the permissions façade answering false. The gate is read at 1564 before any text is built and its answer changes what the text says rather than refusing the request: `privilegedmask` stays 0 (1565-1566), and 1641-1642 writes `UUID.ZeroString` for the asset id because `includeAssets` is false. The reply still goes out to the asker — no path in 1521-1680 refuses one — and because the cached privileged mask is now 0 rather than 1, a later request from a viewer who may edit would rebuild rather than answer from this file.",
            items,
            new JsonArray { TaskInventoryStep(world) });
    }

    /// A notecard whose five permission masks are five distinct figures and whose
    /// `CurrentPermissions` carries [`TiModify`] without `Copy`. The masks are
    /// written on the object the dictionary holds, the way [`AddCard`] writes the
    /// creation date: `AddInventoryItem` (`SceneObjectPartInventory.cs`
    /// 1072-1108) stores the item by reference at 1085 and `TaskInventoryItem`'s
    /// five properties are settable (`TaskInventoryItem.cs` 118-122).
    static JsonObject TaskInventoryNotecardPartialPerms()
    {
        using World world = World.Open();
        world.PrepareTaskInventory(false);
        world.AddPrim(Agent, "notecard box");
        TaskInventoryItem card = AddCard(world, "notes");
        card.BasePermissions = 0x0001_0001;
        card.CurrentPermissions = TiModify;
        card.EveryonePermissions = 0x0000_0004;
        card.GroupPermissions = 0x0000_0008;
        card.NextPermissions = 0x0000_0010;
        var items = new JsonArray { World.ItemRecord(card) };
        return TaskInventoryCase(
            world,
            "task_inventory_notecard_partial_perms",
            "A notecard whose five permission masks are five distinct figures and whose `CurrentPermissions` carries `PermissionMask.Modify` (0x04000, `Util.cs`) without `PermissionMask.Copy` (0x08000). The helpers leave all five masks at `FULL_MASK_PERMISSIONS_GENERAL` (`TaskInventoryItem.cs` 40, 118-122), so every case above carries one figure on the five lines 1594-1598 write and no line can be told from another: a builder that wrote `BasePermissions` on the `owner_mask` line would match all of them. These five are distinct and permuted against the script case's, so each of the five carries a figure of its own on both sides. The gate at 1564 answers true as in every open case, so the switch at 1624-1637 is reached, and its notecard arm at 1627 asks that `CurrentPermissions` carry *either* bit — Modify alone answers yes — so 1638 exposes the asset id. The script case below carries the same one bit and the LSL arm's both-bits test refuses it, so the two recordings agree on every line but `asset_id` and part company on the one line the switch writes.",
            items,
            new JsonArray { TaskInventoryStep(world) });
    }

    /// The same one bit on an LSL script, and the arm of the switch that asks for
    /// both bits rather than either.
    static JsonObject TaskInventoryScriptPartialPerms()
    {
        using World world = World.Open();
        world.PrepareTaskInventory(false);
        world.AddPrim(Agent, "script box");
        TaskInventoryItem script = AddScriptItem(world, "plain", 0);
        script.BasePermissions = 0x0000_0020;
        script.CurrentPermissions = TiModify;
        script.EveryonePermissions = 0x0000_0040;
        script.GroupPermissions = 0x0000_0080;
        script.NextPermissions = 0x0000_0100;
        var items = new JsonArray { World.ItemRecord(script) };
        return TaskInventoryCase(
            world,
            "task_inventory_script_partial_perms",
            "The same one bit on an LSL script, and the arm of the switch at 1624-1637 that asks for both bits rather than either: `(CurrentPermissions & (Modify | Copy)) == (Modify | Copy)` at 1628-1629, false here, so 1638 writes `UUID.ZeroString` while the gate at 1564 is still open and `privilegedmask` is 1. That is the reading `task_inventory_deny_assets` cannot carry. There the zero comes from 1641-1642 because `includeAssets` is false and the switch is never reached; here it comes from 1638 with the switch reached and answered, so a builder that dropped the switch, or that read the gate's answer where the switch belongs, exposes this asset id where the recording zeroes it. The five masks are five distinct figures permuted against the notecard case's, for the reason its `why` gives, and the item is the same plain script the `task_inventory_script_plain` case holds so the two differ in the masks and in nothing else the text carries.",
            items,
            new JsonArray { TaskInventoryStep(world) });
    }

    #endregion

    #region The asset transfer (Q939)

    /// The 96-byte parameter block a viewer sends. `MakeAssetRequest` reads the
    /// request id out of it at 80 for an inventory item and at 0 for a plain
    /// asset (13295-13301), `HandleSimInventoryTransferRequestWithPermsCheck`
    /// reads the task at 48 and the item at 64 (10225-10226), and `SendAsset`'s
    /// source-3 arm hands the whole block back (3751-3754) — so every byte of it
    /// is in the recording. The block is 96 bytes because that is what the
    /// viewer's packet carries; the pin reads no length and checks none.
    ///
    /// The request id goes in at **both** 0 and 80, because the two roads read
    /// different offsets and neither reads the other's: a source-2 request
    /// takes 0 and ignores 48, 64 and 80, and a source-3 request takes 48, 64
    /// and 80 and ignores 0. One helper therefore serves both, and a case that
    /// means one road passes the id that road reads. Putting it at 80 alone is
    /// what the first run of this did, and every source-3 case then asked
    /// `LocalAssetServiceConnector.Get` for `UUID.Zero` — which 248-249 refuses
    /// without calling the handler — so all ten of them recorded nothing.
    static byte[] TransferParams(UUID taskId, UUID itemId, UUID requestId)
    {
        byte[] parameters = new byte[96];
        Array.Copy(requestId.GetBytes(), 0, parameters, 0, 16);
        Array.Copy(taskId.GetBytes(), 0, parameters, 48, 16);
        Array.Copy(itemId.GetBytes(), 0, parameters, 64, 16);
        Array.Copy(requestId.GetBytes(), 0, parameters, 80, 16);
        return parameters;
    }

    /// Store one asset in the scene's asset service, the way
    /// `TaskInventoryHelpers.AddNotecard` (69-77) stores a card's text:
    /// `AssetHelpers.CreateAsset` (`AssetHelpers.cs` 155-160) builds the
    /// `AssetBase` with the type and the creator it is given and the data it
    /// holds, and `Scene.AssetService.Store` (`AssetService.cs` 170-186) puts it
    /// in the test store `LocalAssetServiceConnector` reads back.
    static void Store(World world, UUID id, AssetType type, byte[] data)
    {
        AssetBase asset = AssetHelpers.CreateAsset(id, type, data, UUID.Zero);
        UUID stored = UUID.Parse(world.Scene.AssetService.Store(asset));
        if (stored != id)
            throw new InvalidOperationException($"the asset service stored {id} as {stored}");
    }

    /// The `InventoryType` a case's `AssetType` goes with, the pairing the pin's
    /// own helpers make (`TaskInventoryHelpers.cs` 76-78 notecard with notecard,
    /// 143-146 LSLText with LSL) and the only other pairing the transfer cases
    /// need.
    static InventoryType InventoryTypeOf(AssetType type) => type switch
    {
        AssetType.Notecard => InventoryType.Notecard,
        AssetType.LSLText => InventoryType.LSL,
        AssetType.Texture => InventoryType.Texture,
        _ => throw new InvalidOperationException($"{type} has no inventory type here"),
    };

    static JsonObject AssetRecord(UUID id, AssetType type, int bytes) => new()
    {
        ["asset_id"] = id.ToString(),
        ["type"] = (sbyte)type,
        ["bytes"] = bytes,
    };

    /// The figures every transfer case shares: who the viewer is, the region,
    /// the transfer id and the channel the request carries, and the prim when
    /// the case stored one.
    static JsonObject TransferSetup(World world)
    {
        var setup = new JsonObject
        {
            ["agent"] = Agent.ToString(),
            ["session"] = Session.ToString(),
            ["region"] = Region.ToString(),
            ["transfer_id"] = XferTransfer.ToString(),
            ["channel_type"] = 2,
            ["params_len"] = 96,
        };
        if (world.Prim is not null)
        {
            setup["prim"] = new JsonObject
            {
                ["uuid"] = world.Prim.UUID.ToString(),
                ["local_id"] = (long)world.Prim.LocalId,
                ["owner_id"] = world.Prim.OwnerID.ToString(),
                ["owner_mask"] = (long)world.Prim.OwnerMask,
            };
        }
        return setup;
    }

    /// The five permissions-façade readings the request takes: three read the
    /// way `HandleTransferRequest` (10192) and `HandleSimInventoryTransferRequestWithPermsCheck`
    /// (10260, 10265) read them and two the way `CanGetAgentInventoryItem`
    /// (1364, 1372) reads them, plus whether the inventory-access module and
    /// the inventory service are registered at all — the `else { return; }` at
    /// 10323-10326 that a bare test scene answers.
    ///
    /// `CanGetAgentInventoryItem` is deliberately **not** read here: it sends an
    /// `AgentAlertMessage` on both of its refusals (1366, 1374), so probing it
    /// before a step would put a packet in the outbox that the step's drain then
    /// recorded as though the request had sent it. The step's own `sent` array
    /// carries that alert.
    static JsonObject TransferGate(World world, UUID itemId, UUID primId) => new()
    {
        ["bypass_permissions"] = world.Scene.Permissions.BypassPermissions(),
        ["can_edit_script"] = world.Scene.Permissions.CanEditScript(itemId, primId, Agent),
        ["can_edit_notecard"] = world.Scene.Permissions.CanEditNotecard(itemId, primId, Agent),
        ["can_view_script"] = world.Scene.Permissions.CanViewScript(itemId, UUID.Zero, Agent),
        ["can_view_notecard"] = world.Scene.Permissions.CanViewNotecard(itemId, UUID.Zero, Agent),
        ["inventory_access_registered"] =
            world.Scene.RequestModuleInterface<IInventoryAccessModule>() is not null,
        ["inventory_service_registered"] =
            world.Scene.RequestModuleInterface<IInventoryService>() is not null,
    };

    /// One step: the viewer's `TransferRequest` through `ProcessInPacket` under
    /// the synchronous switch, then the datagrams the outboxes hold. The request
    /// is recorded in the form a sender puts on the socket, which for a
    /// zerocoded message is not the form OpenMetaverse's `ToBytes` writes.
    static JsonObject TransferRequestStep(
        World world, int sourceType, UUID taskId, UUID itemId, UUID requestId, bool zerocode)
    {
        byte[] parameters = TransferParams(taskId, itemId, requestId);
        byte[] wire;
        using (world.Synchronous())
            wire = world.TransferRequest(XferTransfer, 2, sourceType, parameters, zerocode);
        var step = new JsonObject
        {
            ["op"] = "transfer_request",
            ["source_type"] = sourceType,
            ["task_id"] = taskId.ToString(),
            ["item_id"] = itemId.ToString(),
            ["request_id"] = requestId.ToString(),
            ["params"] = Convert.ToHexString(parameters).ToLowerInvariant(),
            ["zerocoded"] = zerocode,
            ["request"] = Convert.ToHexString(wire).ToLowerInvariant(),
        };
        step["sent"] = world.DrainTransfers();
        return step;
    }

    /// The same step for a `TransferAbort` (155), whose handler is empty.
    static JsonObject TransferAbortStep(World world, bool zerocode)
    {
        byte[] wire;
        using (world.Synchronous())
            wire = world.TransferAbort(XferTransfer, 2, zerocode);
        var step = new JsonObject
        {
            ["op"] = "transfer_abort",
            ["transfer_id"] = XferTransfer.ToString(),
            ["channel_type"] = 2,
            ["zerocoded"] = zerocode,
            ["request"] = Convert.ToHexString(wire).ToLowerInvariant(),
        };
        step["sent"] = world.DrainTransfers();
        return step;
    }

    /// The case's own document: what the world was set up with, the gate
    /// readings, and the steps with what each one sent.
    static JsonObject TransferCase(
        World world, string name, string why, JsonObject setup, JsonArray steps) =>
        new()
        {
            ["name"] = name,
            ["why"] = why,
            ["setup"] = setup,
            ["steps"] = steps,
        };

    static JsonObject TransferAssetPlain()
    {
        using World world = World.Open();
        Store(world, XferPlainAsset, AssetType.Texture, Pattern(XferPlainModulus, XferPlainBytes));
        JsonObject setup = TransferSetup(world);
        setup["asset"] = AssetRecord(XferPlainAsset, AssetType.Texture, XferPlainBytes);
        setup["gate"] = TransferGate(world, UUID.Zero, UUID.Zero);
        return TransferCase(
            world,
            "transfer_asset_plain",
            "Source Asset (2), the one source with no permission gate at all: `HandleTransferRequest` tests SimInventoryItem at 10198 and SimEstate at 10212 and Asset falls through to `MakeAssetRequest` at 10220 with `requestID` read from `Params[0..16]` (13297). The asset is a 1500-byte texture, so `CalculateNumPackets` (13386-13399) answers 3 and `SendAsset`'s splitting arm (3771-3807) writes three chunks of 600, 600 and 300 with statuses 0, 0 and 1 — the last-packet bit is the only thing that says the transfer is over. `TransferInfo` goes first with `Size` 1500 and, on this arm, a fresh twenty-byte parameter block: the requested asset id at 0-16 and `Utils.IntToBytes(asset.Type)` at 16-20 (3746-3749). The body is the pattern, so the recorded `data` ranges concatenate to it.",
            setup,
            new JsonArray
            {
                TransferRequestStep(
                    world, (int)SourceType.Asset, UUID.Zero, UUID.Zero, XferPlainAsset, true),
            });
    }

    static JsonObject TransferAssetScript()
    {
        using World world = World.Open();
        Store(world, XferScriptAsset, AssetType.LSLText,
            Pattern(XferPlainModulus, 400));
        JsonObject setup = TransferSetup(world);
        setup["asset"] = AssetRecord(XferScriptAsset, AssetType.LSLText, 400);
        setup["gate"] = TransferGate(world, UUID.Zero, UUID.Zero);
        return TransferCase(
            world,
            "transfer_asset_script",
            "The same source over an LSLText asset, and the one refusal `AssetReceived` makes on its own: 13364-13366 returns when the request's source is Asset and the asset's type is LSLText, before `SendAsset` is reached, so nothing goes on the wire and no `TransferInfo` says so either. The asset is stored and readable — `MakeAssetRequest` fetched it — which is what makes this a refusal of the *source* and not of the asset: the same id asked for through source 3 is delivered (transfer_prim_script).",
            setup,
            new JsonArray
            {
                TransferRequestStep(
                    world, (int)SourceType.Asset, UUID.Zero, UUID.Zero, XferScriptAsset, true),
            });
    }

    static JsonObject TransferAssetNotFound()
    {
        using World world = World.Open();
        // Every shipped region config registers an inventory-access module —
        // Standalone.ini 22 and Grid.ini 24 with `BasicInventoryAccessModule`,
        // the two hypergrid configs with `HGInventoryAccessModule` — so the
        // module is there in a real region and the case records one. Without it
        // the null arm below throws and the viewer is left with nothing, which
        // is why this case registers it and says so.
        world.PrepareInventoryAccess();
        JsonObject setup = TransferSetup(world);
        setup["missing_asset"] = XferMissingAsset.ToString();
        setup["gate"] = TransferGate(world, UUID.Zero, UUID.Zero);
        return TransferCase(
            world,
            "transfer_asset_not_found",
            "Source Asset over an id nothing stored. `LocalAssetServiceConnector.Get` (231-265) has no cache in this scene — `SceneHelpers()` passes null (80), so `m_Cache` is null and the cache arm at 235-246 is never taken — and calls `AssetService.Get(id, sender, handler)`, which invokes the handler inline with the null `Get(id)` answers (147-154). `AssetReceived` then takes the `asset is null` arm at 13324-13351: `IsForeignUser` (InventoryAccessModule.cs 1392-1396) sets the URL to the empty string and answers false, so the retry at 13328-13335 never runs, and `SendAssetNotFound` (3810-3821) writes a `TransferInfo` with `Status` -2, `Size` 0 and the request's own ninety-six-byte parameter block verbatim — not the twenty bytes the two success arms write. Note the arm's first line, 13327: `Scene.RequestModuleInterface<IInventoryAccessModule>()` is dereferenced with no null check, and the test scene carries no such module until this case registers one. Run without it the null-reference exception is raised inside the `Util.FireAndForget` callback and swallowed by that wrapper's `catch (Exception e)` (Util.cs 3412-3415), which logs it and returns — so the viewer is left with no packet at all rather than the -2. Every shipped region config registers the module, so this is a test-scene artefact and not a wire behaviour; it is recorded here because the difference between the two runs is the whole of the case's setup.",
            setup,
            new JsonArray
            {
                TransferRequestStep(
                    world, (int)SourceType.Asset, UUID.Zero, UUID.Zero, XferMissingAsset, true),
            });
    }

    static JsonObject TransferPrimNotecard()
    {
        using World world = World.Open();
        world.PreparePermissions(false, null, true, null, null);
        world.AddPrim(Agent, "notecard box");
        Store(world, TiCardAsset, AssetType.Notecard, Pattern(251, 700));
        TaskInventoryItem card = world.AddPrimItem(TiCardItem, TiCardAsset, AssetType.Notecard, "notes", Agent);
        JsonObject setup = TransferSetup(world);
        setup["item"] = World.PrimItemRecord(card);
        setup["asset"] = AssetRecord(TiCardAsset, AssetType.Notecard, 700);
        setup["gate"] = TransferGate(world, TiCardItem, TiPrim);
        return TransferCase(
            world,
            "transfer_prim_notecard",
            "Source SimInventoryItem (3) with a task id, so the item lies in an object (10237). The prim exists, the item exists, its type is Notecard, and `CanEditNotecard(itemID, taskID, agentId)` at 10265 answers true because the case subscribed the façade's handler — the test scene carries no permissions module and every reader answers true when nothing is subscribed (Scene.Permissions.cs 689-701), so this is the gate the pin's own module would run. `MakeAssetRequest` then reads `requestID` from `Params[80..96]` (13298), not from the item, and `SendAsset`'s source-3 arm (3751-3754) hands the viewer's whole ninety-six-byte block back as the `TransferInfo`'s parameters. 700 bytes is two chunks: 600 and 100.",
            setup,
            new JsonArray
            {
                TransferRequestStep(
                    world, (int)SourceType.SimInventoryItem, TiPrim, TiCardItem, TiCardAsset, true),
            });
    }

    static JsonObject TransferPrimNotecardDenied()
    {
        using World world = World.Open();
        world.PreparePermissions(false, null, false, null, null);
        world.AddPrim(Agent, "notecard box");
        Store(world, TiCardAsset, AssetType.Notecard, Pattern(251, 700));
        TaskInventoryItem card = world.AddPrimItem(TiCardItem, TiCardAsset, AssetType.Notecard, "notes", Agent);
        JsonObject setup = TransferSetup(world);
        setup["item"] = World.PrimItemRecord(card);
        setup["asset"] = AssetRecord(TiCardAsset, AssetType.Notecard, 700);
        setup["gate"] = TransferGate(world, TiCardItem, TiPrim);
        return TransferCase(
            world,
            "transfer_prim_notecard_denied",
            "The same request with `CanEditNotecard` answered false, which is `PermissionsModule.CanEditNotecard` (1443-1518) for an agent who may not edit the object. 10265-10266 returns with no log line and no packet: the refusal is silent, and the only thing in the recording that says which of the two silences this is — the gate's or a missing item's — is the `can_edit_notecard` reading beside it.",
            setup,
            new JsonArray
            {
                TransferRequestStep(
                    world, (int)SourceType.SimInventoryItem, TiPrim, TiCardItem, TiCardAsset, true),
            });
    }

    static JsonObject TransferPrimScript()
    {
        using World world = World.Open();
        world.PreparePermissions(false, true, null, null, null);
        world.AddPrim(Agent, "script box");
        Store(world, TiScriptAsset, AssetType.LSLText, Pattern(251, 380));
        TaskInventoryItem script =
            world.AddPrimItem(TiScriptItem, TiScriptAsset, AssetType.LSLText, "main", Agent);
        JsonObject setup = TransferSetup(world);
        setup["item"] = World.PrimItemRecord(script);
        setup["asset"] = AssetRecord(TiScriptAsset, AssetType.LSLText, 380);
        setup["gate"] = TransferGate(world, TiScriptItem, TiPrim);
        return TransferCase(
            world,
            "transfer_prim_script",
            "Source 3 over an LSLText item with `CanEditScript` (10260-10261) answered true. This is the same asset `transfer_asset_script` refused on source 2, and the two together are what witnesses that `AssetReceived`'s refusal at 13364-13366 is on the request's source and not on the asset's. 380 bytes is one chunk under `MaxTransferBytesPerPacket`, so `SendAsset` takes the `NumPackets == 1` arm at 3760-3767 and writes a single `TransferPacket` with `Status` 1.",
            setup,
            new JsonArray
            {
                TransferRequestStep(
                    world, (int)SourceType.SimInventoryItem, TiPrim, TiScriptItem, TiScriptAsset, true),
            });
    }

    static JsonObject TransferPrimScriptDenied()
    {
        using World world = World.Open();
        world.PreparePermissions(false, false, null, null, null);
        world.AddPrim(Agent, "script box");
        Store(world, TiScriptAsset, AssetType.LSLText, Pattern(251, 380));
        TaskInventoryItem script =
            world.AddPrimItem(TiScriptItem, TiScriptAsset, AssetType.LSLText, "main", Agent);
        JsonObject setup = TransferSetup(world);
        setup["item"] = World.PrimItemRecord(script);
        setup["asset"] = AssetRecord(TiScriptAsset, AssetType.LSLText, 380);
        setup["gate"] = TransferGate(world, TiScriptItem, TiPrim);
        return TransferCase(
            world,
            "transfer_prim_script_denied",
            "The same request with `CanEditScript` answered false: 10260-10261 returns, silently, as the notecard arm does.",
            setup,
            new JsonArray
            {
                TransferRequestStep(
                    world, (int)SourceType.SimInventoryItem, TiPrim, TiScriptItem, TiScriptAsset, true),
            });
    }

    static JsonObject TransferPrimMissing()
    {
        using World world = World.Open();
        world.PreparePermissions(false, null, true, null, null);
        world.AddPrim(Agent, "notecard box");
        Store(world, TiCardAsset, AssetType.Notecard, Pattern(251, 700));
        TaskInventoryItem card = world.AddPrimItem(TiCardItem, TiCardAsset, AssetType.Notecard, "notes", Agent);
        JsonObject setup = TransferSetup(world);
        setup["item"] = World.PrimItemRecord(card);
        setup["missing_prim"] = XferMissingPrim.ToString();
        setup["missing_item"] = XferMissingItem.ToString();
        setup["gate"] = TransferGate(world, XferMissingItem, XferMissingPrim);
        return TransferCase(
            world,
            "transfer_prim_missing",
            "Two silences with log lines, in one world. The first step names a prim the region does not hold, so `GetSceneObjectPart` answers null and 10241-10247 logs \"prim does not exist\" and returns. The second names the prim that is there but an item it does not hold, so `GetInventoryItem` answers null and 10249-10256 logs \"item does not exist\". Neither reaches `MakeAssetRequest`, and neither sends a packet — the viewer waits. Both readings are the same shape on the wire and the two log lines are the only thing that tells them apart, which is why the case records both steps against one world.",
            setup,
            new JsonArray
            {
                TransferRequestStep(
                    world, (int)SourceType.SimInventoryItem,
                    XferMissingPrim, XferMissingItem, TiCardAsset, true),
                TransferRequestStep(
                    world, (int)SourceType.SimInventoryItem, TiPrim, XferMissingItem, TiCardAsset, true),
            });
    }

    static JsonObject TransferPrimTypeMismatch()
    {
        using World world = World.Open();
        world.PreparePermissions(false, null, null, null, null);
        world.AddPrim(Agent, "texture box");
        Store(world, XferOtherAsset, AssetType.Texture, Pattern(251, 200));
        TaskInventoryItem other =
            world.AddPrimItem(XferOtherItem, XferOtherAsset, AssetType.Texture, "layer", Agent);
        JsonObject setup = TransferSetup(world);
        setup["item"] = World.PrimItemRecord(other);
        setup["asset"] = AssetRecord(XferOtherAsset, AssetType.Texture, 200);
        setup["requested_asset"] = XferPlainAsset.ToString();
        setup["gate"] = TransferGate(world, XferOtherItem, TiPrim);
        return TransferCase(
            world,
            "transfer_prim_type_mismatch",
            "A texture item, so the request takes the `else` arm at 10268-10313 — the one the TODO comment above it says should move into an IPermissionsModule. Four checks pass before the fifth fires: the prim is the agent's (10272), its `OwnerMask` carries Modify (10280 — `_ownerMask` defaults to `PermissionMask.All | PermissionMask.Export`, SceneObjectPart.cs 556), the item's `OwnerID` is the agent's (10288, set by the case because `AddInventoryItem` does not set it) and `CurrentPermissions` carries Modify, Copy and Transfer together (10296-10299, the helpers' default). Then `tii.AssetID != requestID` at 10306-10311 logs the mismatch and returns: the viewer asked for one asset and named another, and the item's own asset is not what it gets.",
            setup,
            new JsonArray
            {
                TransferRequestStep(
                    world, (int)SourceType.SimInventoryItem, TiPrim, XferOtherItem, XferPlainAsset, true),
            });
    }

    static JsonObject TransferAgentItem()
    {
        using World world = World.Open();
        world.PreparePermissions(false, null, null, null, true);
        world.PrepareInventoryAccess();
        Store(world, XferAgentCardAsset, AssetType.Notecard, Pattern(251, 900));
        InventoryItemBase item =
            world.AddAgentItem(XferAgentItem, XferAgentCardAsset, AssetType.Notecard, "own notes");
        JsonObject setup = TransferSetup(world);
        setup["agent_item"] = AgentItemRecord(item);
        setup["asset"] = AssetRecord(XferAgentCardAsset, AssetType.Notecard, 900);
        setup["gate"] = TransferGate(world, XferAgentItem, UUID.Zero);
        return TransferCase(
            world,
            "transfer_agent_item",
            "Source 3 with a **nil** task id, so the item lies in the viewer's own inventory and the branch at 10315-10327 runs. That branch needs an `IInventoryAccessModule`; the bare test scene has none and answers the `else { return; }` at 10323-10326, so the case registers the pin's own `InventoryAccessModule` and `CanGetAgentInventoryItem` (1343-1389) is the pin's. It reads the item through `GetItem(remoteClient.AgentId, itemID)` at 1345 — the scene's own inventory service, `SceneHelpers.cs` 185-187 — finds no library service to fall back to, takes the Notecard arm at 1370-1377 where `CanViewNotecard` answers true, and matches `assetRequestItem.AssetID != requestID` at 1379-1386. 900 bytes is two chunks: 600 and 300.",
            setup,
            new JsonArray
            {
                TransferRequestStep(
                    world, (int)SourceType.SimInventoryItem, UUID.Zero, XferAgentItem, XferAgentCardAsset, true),
            });
    }

    static JsonObject TransferAgentItemUnknown()
    {
        using World world = World.Open();
        world.PreparePermissions(false, null, null, null, null);
        world.PrepareInventoryAccess();
        JsonObject setup = TransferSetup(world);
        setup["missing_item"] = XferMissingItem.ToString();
        setup["gate"] = TransferGate(world, XferMissingItem, UUID.Zero);
        return TransferCase(
            world,
            "transfer_agent_item_unknown",
            "Source 3 with a nil task id and an item the viewer's inventory does not hold. `CanGetAgentInventoryItem` reads it at 1345, finds nothing, tries `ILibraryService.LibraryRootFolder.FindItem` at 1349-1352 — the test scene registers no library service, so that is null — and answers false at 1355 with no log line. 10320-10321 returns, silently. This is the second of the two silences `transfer_prim_missing` records, and the one a viewer's own inventory produces.",
            setup,
            new JsonArray
            {
                TransferRequestStep(
                    world, (int)SourceType.SimInventoryItem, UUID.Zero, XferMissingItem, XferPlainAsset, true),
            });
    }

    static JsonObject TransferAgentItemScriptDenied()
    {
        using World world = World.Open();
        world.PreparePermissions(false, null, null, false, null);
        world.PrepareInventoryAccess();
        Store(world, XferAgentScriptAsset, AssetType.LSLText, Pattern(251, 300));
        InventoryItemBase item =
            world.AddAgentItem(XferAgentScriptItem, XferAgentScriptAsset, AssetType.LSLText, "own script");
        JsonObject setup = TransferSetup(world);
        setup["agent_item"] = AgentItemRecord(item);
        setup["asset"] = AssetRecord(XferAgentScriptAsset, AssetType.LSLText, 300);
        setup["gate"] = TransferGate(world, XferAgentScriptItem, UUID.Zero);
        return TransferCase(
            world,
            "transfer_agent_item_script_denied",
            "A script in the viewer's own inventory with `CanViewScript` answered false. This is the one refusal in the whole path that is **not** silent: `CanGetAgentInventoryItem` calls `remoteClient.SendAgentAlertMessage(\"Insufficient permissions to view script\", false)` at 1366 before it returns false, and `SendAgentAlertMessage` (3232-3244) prepends the slash and puts an `AgentAlertMessage` on the task category. The recorded `sent` array therefore carries that packet and no transfer, and the alert's text is what a Ferroan port has to reproduce byte for byte. The Notecard arm at 1374 sends the same sentence with \"notecard\" for it.",
            setup,
            new JsonArray
            {
                TransferRequestStep(
                    world, (int)SourceType.SimInventoryItem, UUID.Zero, XferAgentScriptItem, XferAgentScriptAsset, true),
            });
    }

    static JsonObject TransferEstateCovenant()
    {
        using World world = World.Open();
        Store(world, XferCovenantAsset, AssetType.Texture, Pattern(251, 130));
        world.Scene.RegionInfo.RegionSettings.Covenant = XferCovenantAsset;
        JsonObject setup = TransferSetup(world);
        setup["asset"] = AssetRecord(XferCovenantAsset, AssetType.Texture, 130);
        setup["covenant"] = world.Scene.RegionInfo.RegionSettings.Covenant.ToString();
        setup["gate"] = TransferGate(world, UUID.Zero, UUID.Zero);
        return TransferCase(
            world,
            "transfer_estate_covenant",
            "Source SimEstate (4). The viewer cannot name the asset: 10212-10217 reads `RegionInfo.RegionSettings.Covenant` into `taskID` and falls through to `MakeAssetRequest`, whose switch takes the SimEstate arm (13299) and uses that id. No permission gate runs — the branch is `else if` and the covenant is the region's own. What is worth recording is what comes back: `AssetReceived` sets `source` to Asset and leaves `requestID` at `UUID.Zero` unless the request's source is 2 or 3 (13321, 13353-13362), so a covenant answer takes `SendAsset`'s **source-2** arm at 3744-3750 and its parameters are a fresh twenty bytes — sixteen zeros where the requested asset id would go, then the asset's type code. The viewer is told nothing about which asset it got beyond the type.",
            setup,
            new JsonArray
            {
                TransferRequestStep(
                    world, (int)SourceType.SimEstate, UUID.Zero, UUID.Zero, UUID.Zero, true),
            });
    }

    static JsonObject TransferBypassInventoryItem()
    {
        using World world = World.Open();
        world.AddPrim(Agent, "notecard box");
        Store(world, TiCardAsset, AssetType.Notecard, Pattern(251, 700));
        TaskInventoryItem card = world.AddPrimItem(TiCardItem, TiCardAsset, AssetType.Notecard, "notes", Agent);
        Store(world, XferPlainAsset, AssetType.Texture, Pattern(XferPlainModulus, XferPlainBytes));
        JsonObject setup = TransferSetup(world);
        setup["item"] = World.PrimItemRecord(card);
        setup["asset"] = AssetRecord(XferPlainAsset, AssetType.Texture, XferPlainBytes);
        setup["gate"] = TransferGate(world, TiCardItem, TiPrim);
        return TransferCase(
            world,
            "transfer_bypass_inventory_item",
            "The same request `transfer_prim_missing`'s second step asks — a task id whose item does not exist — with **no permissions subscription at all**, which is what the test scene carries and what `PermissionsModule`'s `m_bypassPermissions` is false under only when the module is absent. `Scene.Permissions.BypassPermissions()` (222-234) then answers true, the gate at 10198-10211 is skipped, `HandleSimInventoryTransferRequestWithPermsCheck` never runs, and `MakeAssetRequest` at 10220 reads `Params[80..96]` — the id the **viewer** named — and delivers it. Nothing checked that the item exists, that it is the one named, or that the viewer may read it. `serverside_object_permissions = true` (PermissionsModule.cs 158) is what stands between a region and this, and it is configuration rather than code.",
            setup,
            new JsonArray
            {
                TransferRequestStep(
                    world, (int)SourceType.SimInventoryItem, TiPrim, XferMissingItem, XferPlainAsset, true),
            });
    }

    static JsonObject TransferAbortIgnored()
    {
        using World world = World.Open();
        JsonObject setup = TransferSetup(world);
        setup["gate"] = TransferGate(world, UUID.Zero, UUID.Zero);
        return TransferCase(
            world,
            "transfer_abort",
            "`HandleTransferAbort` (11586-11588) is registered `false` at 8530 so the pin dispatches it synchronously, and its body is empty. A viewer that abandons a transfer — closes the notecard panel mid-walk, the way `abort_mid_walk` does for a download — gets no answer and no abort: `SendTransferAbort` (3318-3325) exists and writes a `TransferAbort` on the **task** category, but nothing in the transfer path calls it. The recorded `sent` array is empty.",
            setup,
            new JsonArray { TransferAbortStep(world, true) });
    }

    /// The agent-inventory item as the pin stored it, on the fields the gate and
    /// `SendAsset` read: the two ids it compares (1379), the type its two view
    /// gates switch on (1362, 1370), and the owner the service's own read
    /// carries.
    static JsonObject AgentItemRecord(InventoryItemBase item) => new()
    {
        ["item_id"] = item.ID.ToString(),
        ["asset_id"] = item.AssetID.ToString(),
        ["name"] = item.Name,
        ["asset_type"] = item.AssetType,
        ["inv_type"] = item.InvType,
        ["owner"] = item.Owner.ToString(),
        ["current_permissions"] = item.CurrentPermissions,
        ["group_id"] = item.GroupID.ToString(),
    };

    #endregion

    #region The viewer's New Script (Q897)

    /// The prim before the step: the five masks and the group's three effective
    /// figures the region's permissions module reads at `PermissionsModule.cs`
    /// 956 and 984, the part's scripted flag, and the inventory serial. The serial
    /// is here and again on the state after, because
    /// "the serial did not step" is the refused case's whole claim and a figure
    /// recorded once cannot make it.
    static JsonObject RezPrimBefore(World world)
    {
        SceneObjectPart prim = world.Prim;
        SceneObjectGroup group = prim.ParentGroup;
        return new JsonObject
        {
            ["uuid"] = prim.UUID.ToString(),
            ["name"] = prim.Name,
            ["owner_id"] = group.OwnerID.ToString(),
            ["base_mask"] = prim.BaseMask,
            ["owner_mask"] = prim.OwnerMask,
            ["group_mask"] = prim.GroupMask,
            ["everyone_mask"] = prim.EveryoneMask,
            ["next_owner_mask"] = prim.NextOwnerMask,
            ["group_id"] = group.GroupID.ToString(),
            // The three figures `AggregatePerms` (`SceneObjectGroup.Inventory.cs`
            // 346-445) leaves on the group and `GetObjectPermissions`
            // (`PermissionsModule.cs` 956 and 984) reads. `EffectiveEveryOnePerms`
            // is `everyone & owner` at 425-429 with `Modify` cleared at 417, so it
            // never carries `Modify` and a prim the asker does not own refuses at
            // 2460-2461 whatever the part's own masks say.
            ["effective_owner_perms"] = group.EffectiveOwnerPerms,
            ["effective_group_or_everyone_perms"] = group.EffectiveGroupOrEveryOnePerms,
            ["effective_everyone_perms"] = group.EffectiveEveryOnePerms,
            ["scripted_flag"] = (prim.Flags & PrimFlags.Scripted) != 0,
            ["inventory_serial"] = (long)world.InventorySerial(),
        };
    }

    /// One rez case's document: the prim before, the steps, the inventory after,
    /// the gate's readings of its last call and the start callback's arguments.
    static JsonObject RezScriptCase(
        string name, string why, World world, JsonObject before, JsonArray steps) =>
        new()
        {
            ["name"] = name,
            ["why"] = why,
            ["prim_before"] = before,
            ["steps"] = steps,
            ["state"] = world.RezState(),
            ["gate"] = world.Gate.Readings,
            ["start"] = world.Start.Readings,
        };

    static JsonObject RezScriptNewLsl()
    {
        using World world = World.Open();
        world.PrepareRezScript();
        world.AddPrim(Agent, "script box");
        JsonObject before = RezPrimBefore(world);
        var steps = new JsonArray { world.RezScript(world.Prim.UUID, "plain", Agent, RezCreator) };
        return RezScriptCase(
            "rez_script_new_lsl",
            "A viewer asks the region for a new script in a prim it owns, and this is the case the other three are read against. The viewer's message is the pin's own `HandleRezScript` (`LLClientView.cs` 10652-10686), which the packet table registers asynchronous (8615) and `ProcessPacketMethod` queues on `m_asyncPacketProcess` (781-786) — the queue `JobEngine` drops every job on before `Start()`, so the handler body is invoked by reflection exactly as the download and task-inventory handlers are, and only the queueing layer is bypassed. The handler's agent and session test (10659-10660), the `InventoryItemBase` it builds from the `InventoryBlock` (10663-10683) and the `OnRezScript` raise (10685) are the pin's. The raise reaches `Scene.RezScript` (2575-2585) only because `PrepareRezScript` called `Scene.SubscribeToClientInventoryEvents` (`Scene.cs` 3670-3690), whose 3685 is the subscription; without it the handler raises into nothing. `RezScript` takes the new-script branch because `InventoryBlock.ItemID` is zero (2579-2580), and the `transactionID` it is handed (10685) is never read on that branch and `UpdateBlock.ObjectLocalID` is read only by the other one (2582), so both carry a fixed figure that would show if the branch were the wrong one. The gate at 2680 is the region's own permissions module and not a stand-in, and the readings record what the scene held when it was asked. `PrepareRezScript` seats the agent first, through `SceneHelpers.AddScenePresence` (`SceneHelpers.cs` 520-561) with pinned session ids, because `CanCreateObjectInventory` (`PermissionsModule.cs` 2445-2470) reads `GetScenePresence` at 2450 and answers false with nothing there, and the viewer-bakes wiring adds no presence of its own — the view's `SceneAgent` (417) is an auto-property nothing here sets. It then installs a `DefaultPermissionsModule` over an ini that sets nothing: `Initialise` (142-176) leaves `m_bypassPermissions` false (158, `serverside_object_permissions` defaulting true, so 2448 does not answer ahead of 2450), the three administrator flags false (85-87, 157, 164-165) and `m_allowedScriptCreators` at its declared default `UserSet.All` (96), which is why the 2463-2467 clause does not refuse here. `AddRegion`'s 300 is the module's own subscription, and the scene `SceneHelpers.SetupScene` builds carries no permissions module of its own (159-162), so this is the region's first and 2680's answer is the module's and not the façade's empty-handler true at 1097. Two handlers of the oracle's own sit on either side of it and decide nothing — one in front counts the entries and reads the scene, one behind is reached only when the façade's loop (1088-1097) did not return false at 2680's call — so `gate.calls` and `gate.allowed` are the module's answer and not a second opinion about it. `gate.perms` and `gate.administrator` are the module's own `GetObjectPermissions` (933-985) and `IsAdministrator` (617-632) put to the same group and asker 2459 and 944 would ask them of, through a subclass that only exposes the two `protected` members the readings need; an earlier revision of this oracle carried a copy of all three, and the copy is what the source declaration beside this row had to deny. Everything from 2680 on is the pin's: `RezNewScript` (2667-2742) resolves the part by folder (2670-2678), asks the gate (2680), takes the default asset because the packet's flags carry no Lua subtype (2692 into `GetDefaultScriptAsset` 211-231, which answers `Constants.DefaultScriptID` = `2074003b-8d5f-40e5-8b20-581c1c50aedb`, `Constants.cs` 72-73), builds the item (2705-2729) and stores it with `AddInventoryItem(taskItem, false)` (2731). Three of the item's fields are not what the packet said, and two of the three the recording witnesses. `GroupID` is overwritten with `m_part.GroupID` at 1081, so the row reads the prim's nil group and not the packet's `00000000-0000-4000-8000-0000000000cc`; and `GroupPermissions` is forced to 0 at 2722 with the line that would have carried it commented out at 2721, so it reads 0 and not the packet's `0x1000`. The third is `ParentID` and `ParentPartID`, which 2709-2710 take from `itemBase.Folder` and 1078-1079 overwrite with the part's own uuid: no case here can tell the two apart, because the one case whose folder names no part answers null at 2677 and stores nothing, and the two that store an item ask for it in the part its folder names. The item's id is the one figure the recording cannot carry: `UUID.Random()` at 2707 is unseeded — two runs of one build draw different figures — so `RezItemRecord` substitutes the nil uuid and `item_id_random` says the substitution happened, the way the download file's random name is normalised. `item_ids_distinct` on the state is the figure that survives it. What runs and what does not, and the state says which is which. `PrepareRezScript` stores the pin's default script asset under `Constants.DefaultScriptID` exactly as the pin's own `LuaDefaultScriptTests.cs` 85-89 does, whose comment says a test region has none until something stores it, so `default_script_asset` is true on all four cases and the fetch at 533 answers. With no engine loaded `CreateScriptInstance` (454-564) skips the parcel-rule block at 472-484, passes `CanRunScript` — the module's handler (1836-1877) reads the region's parcel at `SceneObjectPartInventory.cs` 486, and `PrepareRezScript` makes the test region's stub parcel the asker's own so that 1866-1867 answers — sets `PrimFlags.Scripted` at 492, finds the item at 500, takes the asset at 533, resolves no engine at 555, and raises `OnRezScript` at 557-558 with the arguments `RezNewScript`'s 2732 passed. `start` is that raise: local id 720001, start parameter 0, `postOnRez` false, state source 1, script length 77 and the default text, and `calls` 1. The engine name is null and that is the pin's figure rather than a gap in this recording: `m_defaultScriptEngine` is a `readonly` field with no initializer (`Scene.cs` 432) assigned only at 1077, inside the null test on the `Startup` section at 970, and `SceneHelpers.SetupScene` builds its scene over a bare `IniConfigSource` (`SceneHelpers.cs` 119) that holds no `Startup` section, so 2732 hands a null engine name and 556's `?? engine` leaves it there. A production region reads `YEngine` from 1077 and this one does not. Nothing *runs*: `script_engines` is 0 because the scene loaded no engine, `running_script_count` is 0 (1878-1879, before any item is looked at), and `ResumeScripts` (2739 into `SceneObjectGroup.Inventory.cs` 604-612 into `SceneObjectPartInventory.cs` 1999-2003) returns at 2002-2003 with no engine — so the group-wide resume this row ports is the Rust side's claim and not this recording's. The script is counted, though: `AddActiveScriptCount(1)` at 561 runs once the trigger returns, so `active_scripts` is 1 where an earlier revision of this oracle recorded 0 with the asset absent. `script_errors` is empty because there is no error to store — 559 clears it, and the `StoreScriptError` (536 into 767-773 into 726-745) an absent asset would have made is dropped at 732-735 in any case, that store being seeded only by `CreateScriptInstanceEr` (693-695) and not by this door. The traces the case leaves are `scripted_flag` true, `script_count` 1 (`m_scripts`, filled at 1088-1092), `item_count` 1 and `serial` 1. The Rust side proves the run separately. The case is in a third top-level array, `rez_script_cases`, beside `cases` and `inventory_cases`, for the reason Q856 kept its own array out: what it runs is neither the download machine nor a download answer, and keeping it apart leaves the seventeen download cases and the seven inventory cases to replay byte-identically.",
            world,
            before,
            steps);
    }

    static JsonObject RezScriptNameTaken()
    {
        using World world = World.Open();
        world.PrepareRezScript();
        world.AddPrim(Agent, "script box");
        AddScriptItem(world, "plain", 0);
        JsonObject before = RezPrimBefore(world);
        var steps = new JsonArray { world.RezScript(world.Prim.UUID, "plain", Agent, RezCreator) };
        return RezScriptCase(
            "rez_script_name_taken",
            "The same new script asked for under a name the prim already holds, and the case that proves `RezNewScript`'s 2731 is the non-exclusive add. `AddInventoryItem(taskItem, false)` (1032-1035) delegates to the protected overload (1072-1108), which renames through `FindAvailableInventoryName` (1011-1025) and stores under the new name; the exclusive variant is `AddInventoryItemExclusive` (1041-1059), which removes the row of the same name first and is not what this door calls. So both rows survive: the script the helper stored, with the fixed item and asset uuids the Q856 cases use, and the rezzed one, named `plain 1` by the suffix loop at 1016-1022 and carrying the default asset. `item_count` is 2, `item_ids_distinct` is true — the figure that carries the claim once the rezzed item's random id at 2707 is normalised to the nil uuid — and the serial stepped once, from the 1 the stored script left to the 2, because 1093 raises it per row added. The two rows part company on `item_id_random` as well as on name and asset: the stored one is one of the two fixed ids in `RezFixedItemIds` and reads its own uuid, the rezzed one does not. Everything else is as in `rez_script_new_lsl`, including the permissions module `PrepareRezScript` installed and the two recording handlers either side of it, for the reason `rez_script_new_lsl`'s `why` gives — and the same two figures the asset and the engine leave: `default_script_asset` true because `PrepareRezScript` stored it before the act, `script_engines` 0 because the scene loaded none, so `CreateScriptInstance` (454-564) reaches the trigger at 557-558 on the rezzed row alone — the stored one was never started — and `start` records the same seven arguments the first case does with `calls` 1 and `active_scripts` 1. `ResumeScripts` (2739) still returns at 2002-2003 with no engine, so neither row is resumed and the group walk's second visit is not witnessed here. It is in `rez_script_cases` for the reason that case's `why` gives.",
            world,
            before,
            steps);
    }

    static JsonObject RezScriptNoModify()
    {
        using World world = World.Open();
        world.PrepareRezScript();
        // A prim the asker does not own: `GetObjectPermissions` (933-985) then
        // takes the not-owner arm at 967-984, and `EffectiveEveryOnePerms` has
        // `Modify` cleared at `SceneObjectGroup.Inventory.cs` 417, so 2460-2461
        // refuses whatever the packet's masks say.
        world.AddPrim(RezStranger, "stranger's box");
        JsonObject before = RezPrimBefore(world);
        var steps = new JsonArray { world.RezScript(world.Prim.UUID, "plain", Agent, RezCreator) };
        return RezScriptCase(
            "rez_script_no_modify",
            "A new script refused at the gate, and the case that shows the refusal is the pin's and not the harness's. The prim belongs to `RezStranger`, so `RezNewScript` resolves it at 2670-2678 and then asks `Permissions.CanCreateObjectInventory` at 2680, which enumerates the region's own `DefaultPermissionsModule`, subscribed at `AddRegion`'s 300: the presence is there at 2450 because `PrepareRezScript` put one in through `SceneHelpers.AddScenePresence` (`SceneHelpers.cs` 520-561), the group is there at 2455, and the module's `GetObjectPermissions` (933-985) takes the not-owner arm and answers `EffectiveEveryOnePerms & lockmask` at 984. That figure is `everyone & owner` at `SceneObjectGroup.Inventory.cs` 425-429 with `Modify` cleared at 417, so it carries `Transfer` and nothing else and 2460-2461 refuses. The readings carry the scene the module read and not a narration of its arms: `presence` true, `group_owner_id` the stranger and not the asker, `root_owner_mask`, `effective_owner_perms`, `effective_everyone_perms`, `perms` 8192 — the figure 2460 tests, and carrying no `Modify` — `administrator` false, `calls` 1 and `allowed` false. Which arm inside 933-985 answered is not recorded, because naming an arm is a claim about 958, 961, 967 and 969 that this oracle does not make; the mask the module answered with is. `RezNewScript` returns null at 2686, so `RezScript`'s 2584 sends nothing and `entity_props_after` equals `entity_props_before`, and the inventory is untouched: `item_count` 0, `serial` where `prim_before` left it, `script_count` 0, `script_errors` empty. Note what this case does *not* witness — `CreateScriptInstance` (454-564) is never reached, so neither the stored default asset nor the absent engine is what stopped it: `start.calls` is 0, `active_scripts` 0 and `item_count` 0, and the refusal is `RezNewScript`'s null at 2686. `default_script_asset` is true here anyway, because `PrepareRezScript` stores the asset before the act and not because the act fetched it. The module stands at the values `Initialise` (`PermissionsModule.cs` 142-176) leaves for an ini that sets nothing, `m_allowedScriptCreators` among them at `UserSet.All` (96) and `m_bypassPermissions` false (158), so 2448 does not answer ahead of 2450; without the module the façade's 1097 would answer true for everyone and nothing would be refused. It is in `rez_script_cases` for the reason `rez_script_new_lsl`'s `why` gives.",
            world,
            before,
            steps);
    }

    static JsonObject RezScriptUnknownObject()
    {
        using World world = World.Open();
        world.PrepareRezScript();
        // The scene holds a prim, so the null at 2672 comes from the lookup and
        // not from an empty region: `RezUnknownFolder` names nothing the scene
        // graph holds while `world.Prim.UUID` does.
        world.AddPrim(Agent, "script box");
        JsonObject before = RezPrimBefore(world);
        var steps = new JsonArray { world.RezScript(RezUnknownFolder, "plain", Agent, RezCreator) };
        return RezScriptCase(
            "rez_script_unknown_object",
            "A new script whose folder names no part, and the case that stops before the gate. `RezNewScript` resolves `itemBase.Folder` through `GetSceneObjectPart` at 2670 (`Scene.cs` 5894-5897 into the scene graph) and returns null at 2672-2678 when nothing answers, so 2680's `Permissions.CanCreateObjectInventory` is never asked and neither the module's handler nor either recording handler runs: `gate.calls` is 0, which is the witness, `gate.allowed` false beside it, and `rez_script_new_lsl`'s 1 is the contrast. The rest of the readings stay off the document rather than carry nulls, so a `gate` of two keys says the façade was never entered. The scene is not empty — it holds `script box`, whose uuid the replay can resolve — so the null is the lookup's and not the region's. Nothing observable changes: `entity_props_after` equals `entity_props_before` because `RezScript`'s 2584 has no part to send properties for, the inventory serial did not step, `item_count` is 0, `script_count` 0 and `script_errors` empty, and `CreateScriptInstance` (454-564) is never reached, so `start.calls` is 0, `active_scripts` 0 and `item_count` 0. The four things `PrepareRezScript` put in place — the presence from `SceneHelpers.AddScenePresence` (`SceneHelpers.cs` 520-561), the region's `DefaultPermissionsModule`, the two recording handlers either side of it, and the stored default script asset with its `OnRezScript` witness beside it — are in place and unused here, which is the point: this case says the folder is checked before the gate, not that the gate would have answered. It is in `rez_script_cases` for the reason `rez_script_new_lsl`'s `why` gives.",
            world,
            before,
            steps);
    }

    #endregion

    #region The create-inventory gate (Q897)

    /// <summary>
    /// The pin's own permissions module with the two members the readings read
    /// exposed. Nothing here answers a permission. `CanCreateObjectInventory`
    /// (2445-2470) is the module's and runs behind the handler the pin's own
    /// `Scene.Inventory.RezNewScript` reaches at 2680; `GetObjectPermissions`
    /// (933-985) and `IsAdministrator` (617-632) are the module's too, and they
    /// are declared `protected` and absent from `IPermissionsModule`, so a
    /// subclass is the only way an outside reader can put a question to them.
    ///
    /// An earlier revision of this oracle carried a copy of all three instead,
    /// with the module's fields frozen at their `Initialise` values and the two
    /// predicates it reads answered by hand. The copy is gone: the readings below
    /// are the module's own, taken from the module the region holds, and the
    /// figure a copy would have differed on is a figure the module now answers.
    /// </summary>
    sealed class ObservedPermissionsModule : DefaultPermissionsModule
    {
        /// `GetObjectPermissions(UUID, SceneObjectGroup, bool)` (933-985), the
        /// figure 2459-2461 tests. `denyOnLocked` is the `true` 2459 passes.
        public uint PermissionsOf(UUID user, SceneObjectGroup group, bool denyOnLocked) =>
            GetObjectPermissions(user, group, denyOnLocked);

        /// `IsAdministrator(UUID)` (617-632), the predicate 944 reads ahead of
        /// the arms behind it.
        public bool IsAdmin(UUID user) => IsAdministrator(user);
    }

    /// <summary>
    /// A witness on the handler the pin's façade enumerates
    /// (`Scene.Permissions.cs` 172, delegate 92, loop 1088-1097). It answers
    /// nothing. [`Record`] is subscribed ahead of the module's own handler and
    /// returns true; [`NoteAllowed`] is subscribed behind it and returns true;
    /// so the façade's answer is the module's alone and the two readings beside
    /// it are observations of the scene rather than a second verdict.
    ///
    /// What is recorded is what the scene held at the entry and not what the
    /// module concluded from it: the presence 2450 looks for, the group 2455
    /// looks up, the masks 2459 reads, the asker's rank at 944, and the module's
    /// own answer to `GetObjectPermissions` and `IsAdministrator`. The arm a
    /// refusal came from is not recorded, because naming the arm is the copy's
    /// job and not the scene's: `perms` carrying no `Modify` is the figure 2460
    /// tests, and a reading that said so in words would be a claim about 958,
    /// 961, 967 and 969 that this class does not make.
    /// </summary>
    sealed class CreateInventoryObserver
    {
        readonly Scene m_scene;
        readonly ObservedPermissionsModule m_module;

        /// The arguments and the scene's state at the last entry, written by
        /// [`Record`]. Empty until the façade is entered for the first time,
        /// which is the case whose part resolves to nothing.
        JsonObject m_observed = new();

        public CreateInventoryObserver(Scene scene, ObservedPermissionsModule module)
        {
            m_scene = scene;
            m_module = module;
        }

        /// How many times the façade has been entered. Zero is the witness for
        /// the case whose part resolves to nothing: 2670-2678 answers before 2680.
        public int Calls;

        /// Set by [`NoteAllowed`], which the façade reaches only when the module
        /// answered true, so this is the module's answer and not a guess at it.
        public bool Allowed;

        /// The readings of the last entry, with the two counters the handler
        /// order produces. Read after the act, so both are the act's.
        public JsonObject Readings
        {
            get
            {
                // A clone rather than the object itself, so a caller that holds
                // the readings of one entry does not watch the next overwrite
                // them; `m_observed` is never null, and the two counters go on
                // last so the key order is the same on every run.
                JsonObject read = (JsonObject)m_observed.DeepClone();
                read["calls"] = Calls;
                read["allowed"] = Allowed;
                return read;
            }
        }

        /// Subscribed first, ahead of the module's handler, so it runs on every
        /// entry including the ones the module refuses. 2447 is
        /// `DebugPermissionInformation`, a log line (516-520), and decides
        /// nothing, so there is nothing between it and 2450 to record but the
        /// scene itself.
        public bool Record(int invType, UUID objectID, UUID userID)
        {
            Calls++;
            Allowed = false;

            JsonObject read = new()
            {
                ["inv_type"] = invType,
                ["object_id"] = objectID.ToString(),
                ["user_id"] = userID.ToString(),
            };

            // 2450-2453's question, answered by the scene rather than by the
            // handler that asks it.
            read["presence"] = m_scene.GetScenePresence(userID) is not null;

            // 2455-2457's lookup. A null answers the case whose folder names no
            // part, and the rest of the readings stay off rather than carry a
            // null the replay would have to tell from a missing key.
            SceneObjectGroup group = m_scene.GetGroupByPrim(objectID);
            read["group"] = group is null ? null : group.UUID.ToString();
            read["group_owner_id"] = group is null ? null : group.OwnerID.ToString();

            if (group is not null)
            {
                // 939-941's guard: a group the graph holds has a root, and the
                // key is left off rather than answered with a zero if it does
                // not, so a missing figure and a zero figure stay two things.
                SceneObjectPart root = group.RootPart;
                if (root is not null)
                    read["root_owner_mask"] = root.OwnerMask;

                read["effective_owner_perms"] = group.EffectiveOwnerPerms;
                read["effective_everyone_perms"] = group.EffectiveEveryOnePerms;
                // The two figures the module's own handler reads, put to the
                // module rather than recomputed: 2459 asks the first and 944 the
                // second, and both are the module's.
                read["perms"] = m_module.PermissionsOf(userID, group, true);
                read["administrator"] = m_module.IsAdmin(userID);
            }

            m_observed = read;
            return true;
        }

        /// Subscribed last. The façade's loop returns on the first false
        /// (1093-1095), so this runs only when the module let the call through.
        public bool NoteAllowed(int invType, UUID objectID, UUID userID)
        {
            Allowed = true;
            return true;
        }
    }

    /// <summary>
    /// A witness on <c>EventManager.OnRezScript</c> (`EventManager.cs` 305, the
    /// delegate 304), which is what `CreateScriptInstance` raises at 557-558 with
    /// the seven arguments `RezNewScript`'s 2732 passed. It answers nothing and
    /// changes nothing: the trigger copies the delegate to a local and loops the
    /// invocation list (1828-1849), catching and logging a throw from any one of
    /// them, so a subscription here is reached on the success path and nowhere
    /// else — 542's early return and 494's are both ahead of it. The skip at
    /// 1834-1836 turns away only a delegate whose target is an `IScriptModule`,
    /// and a handler that is not a script engine hears every rez (1824), so this
    /// one is not skipped either; `item.Flags` is 0 on all four cases, which makes
    /// `carriesTarget` false at 1831 in any case.
    ///
    /// The three figures the review asked for are `start_param`, `post_on_rez` and
    /// `state_source`, and 2732 passes 0, false and 1. The other four are here so
    /// a raise cannot be mistaken for another: `local_id` is the prim the trigger
    /// named, `engine` is the string 2732 handed and 556 resolved, and the two
    /// script figures say the text carried was the asset's and not the empty
    /// string the prim-crossing arm passes at 528.
    ///
    /// `engine` is null on every case and that is the pin's figure rather than a
    /// gap in this one. `m_defaultScriptEngine` is a `readonly` field with no
    /// initializer (`Scene.cs` 432), and its one assignment sits at 1077 inside
    /// `if (m_config.Configs["Startup"] is not null)` at 970; `SceneHelpers.SetupScene`
    /// builds its scene over a bare `IniConfigSource` (`SceneHelpers.cs` 119), which
    /// holds no `Startup` section, so every `TestScene` keeps the field null and
    /// hands `CreateScriptInstance` a null engine name. `ResolveScriptEngine`
    /// answers null with no engine loaded and 556's `?? engine` leaves it there. A
    /// production region reads `YEngine` from 1077 and this recording does not.
    /// </summary>
    sealed class RezStartObserver
    {
        /// The arguments and the script's shape at the last raise, written by
        /// [`Observe`]. Empty until the trigger runs for the first time, which is
        /// the two cases that never reach `CreateScriptInstance`.
        JsonObject m_observed = new();

        /// How many times the trigger has raised. Zero is the witness for the two
        /// cases that stop before 557.
        public int Calls;

        /// The readings of the last raise with the counter beside it, so the key
        /// order is the same on every run. A clone rather than the object itself,
        /// for the reason [`CreateInventoryObserver.Readings`] gives.
        public JsonObject Readings
        {
            get
            {
                JsonObject read = (JsonObject)m_observed.DeepClone();
                read["calls"] = Calls;
                return read;
            }
        }

        public void Observe(
            uint localID, UUID itemID, string script, int startParam,
            bool postOnRez, string engine, int stateSource)
        {
            Calls++;

            // The item's id is the random figure 2707 drew, and the row already
            // carries it normalised, so it is not recorded twice.
            JsonObject read = new()
            {
                ["local_id"] = localID,
                ["start_param"] = startParam,
                ["post_on_rez"] = postOnRez,
                ["state_source"] = stateSource,
                ["engine"] = engine,
                ["script_len"] = script?.Length ?? -1,
                ["script_is_default"] = script == Constants.DefaultScriptText,
            };

            m_observed = read;
        }
    }

    #endregion
}