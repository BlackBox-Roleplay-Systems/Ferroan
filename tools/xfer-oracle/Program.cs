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
using OpenMetaverse;
using OpenMetaverse.Packets;
using OpenSim.Framework;
using OpenSim.Region.ClientStack.LindenUDP;
using OpenSim.Region.CoreModules.Agent.Xfer;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Tests.Common;
// The OpenMetaverse package carries its own TokenBucket, so the client
// stack's throttle bucket needs a name of its own here.
using ThrottleBucket = OpenSim.Region.ClientStack.LindenUDP.TokenBucket;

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

    const uint LastPacketBit = 0x8000_0000;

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
                "Source/OpenSim.Region.Framework/Scenes/Scene.cs",
                "Source/OpenSim.Region.Framework/Scenes/Scene.Inventory.cs",
                "Source/OpenSim.Region.Framework/Scenes/Scene.Permissions.cs",
                "Source/OpenSim.Region.Framework/Scenes/SceneObjectPartInventory.cs",
                "Source/OpenSim.Framework/LocklessQueue.cs",
                "Source/OpenSim.Framework/ScriptCompileTarget.cs",
                "Source/OpenSim.Framework/TaskInventoryItem.cs",
                "Source/OpenSim.Framework/Util.cs",
                "Tests/OpenSim.Tests.Common/Helpers/ClientStackHelpers.cs",
                "Tests/OpenSim.Tests.Common/Helpers/SceneHelpers.cs",
                "Tests/OpenSim.Tests.Common/Helpers/TaskInventoryHelpers.cs"),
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
        /// argument `SendUDPPacket` (LLUDPServer.cs 912-923) is not virtual, so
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
    }

    static uint ReadLe32(byte[] data, int offset) =>
        data[offset] | (uint)(data[offset + 1] << 8) | (uint)(data[offset + 2] << 16) | (uint)(data[offset + 3] << 24);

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
}