// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Q716 (P5.13f) — the estate flag write, both of its handlers, measured on the
// pin's own code.
//
// The UDP half is `LLClientView.HandleEstateOwnerMessage`'s `estatechangeinfo`
// case (OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs 11264-11271): the
// gate at 11265 asks `CanIssueEstateCommand(c.m_agentId, false)`, 11267-11268
// convert `ParamList[1]` and `ParamList[2]` with `Convert.ToUInt32` over
// `Utils.BytesToString`, and 11269 raises `OnEstateChangeInfo`, to which
// `EstateManagementModule.EventManager_OnNewClient` subscribes the handler at
// 2343. The handler is `HandleEstateChangeInfo` (2216-2278): the read of
// `AllowEnvironmentOverride` before the assignments (2218), the nine bit tests
// (2220-2266), `StoreEstateSettings` (2268), the parcel-environment clear on
// the allowed-to-disallowed transition (2270-2273), `TriggerEstateInfoChange`
// (2275) and `SendDetailedEstateData` (2277).
//
// The cap half is `EstateChangeInfoCapModule` (OpenSim.Region.ClientStack.LindenCaps/EstateChangeInfo.cs):
// the registration gate at 61-63, `RegionLoaded`'s two stand-downs (91-102),
// `RegisterCaps` (123-130) and `ProcessRequest` (132-196) with its 404, 401,
// 501, 400 and 200. `handleEstateChangeInfoCap` (2280-2307) is the module's
// own entry, reached through the handler the pin registered.
//
// Two things here are stand-ins and one is not. The stand-ins are the three
// interfaces the handler reaches through a scene property or a module lookup —
// `IEstateDataService` (`Scene.EstateDataService` throws when nothing is
// installed, Scene.cs 578-593), `ILandChannel` and `IEnvironmentModule` — and
// each refuses every member but the one the row measures, so a row cannot pass
// on a call the recording did not see. What is not a stand-in is everything
// else: the scene, the estate module, the permissions module, the packet
// classes, the serializers, the (260) writer and the cap's own handler.
//
// `Scene.ClearAllParcelEnvironments` (Scene.cs 6334-6342) is what 2272 calls,
// and it is `LandChannel.ClearAllEnvironments()` (LandChannel.cs 216-221)
// followed by `envM.WindlightRefresh(1, false)` (6340). The per-parcel half —
// `parcels[i].StoreEnvironment(null)` at 220 — is not observable through the
// test harness: `SceneHelpers` installs `TestLandChannel` (203), whose
// `ClearAllEnvironments` is an empty stub, and a real `LandChannel` takes its
// parcels from `LandManagementModule.AllParcels` (139-142), which loads them
// from a database. So the recording land channel measures that 2272 reaches
// the land channel at all, and the per-parcel clear is proved by the Rust
// port's own tests against the cited lines.
//
// `SceneBase` keeps no removal for a registered module interface, so the
// environment module stays registered for the rest of the run. Both groups sit
// after every other group in `Main`, which is what makes that safe.

using System.Collections;
using System.Collections.Specialized;
using System.Net;
using System.Reflection;
using System.Text;
using Nini.Config;
using OpenMetaverse;
using OpenMetaverse.Packets;
using OpenMetaverse.StructuredData;
using OpenSim.Framework;
using OpenSim.Framework.Servers.HttpServer;
using OpenSim.Region.ClientStack.LindenCaps;
using OpenSim.Region.ClientStack.LindenUDP;
using OpenSim.Region.CoreModules.World.Estate;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Services.Interfaces;
using OpenSim.Tests.Common;

public static partial class Program
{
    // The invoice and the session the UDP cases fire with. Neither is drawn, so
    // both are the same on every run; the packet's own transaction id is
    // `UUID.Random()` (6700) and the rows that would carry it carry the
    // `floater` group's sentinel instead.
    static readonly UUID ChangeInvoice = UUID.Parse("00000000-0000-0000-0000-0000000000f1");
    static readonly UUID ChangeSession = UUID.Parse("00000000-0000-0000-0000-0000000000f2");
    /// The cap group's own region.
    static readonly UUID ChangeRegionId = UUID.Parse("00000000-0000-0000-0000-0000000000f6");
    /// The second estate the cap cases act on: the region's own owner, added as
    /// a scene presence so 140's `TryGetScenePresence` answers for it. The two
    /// ids are written out and not taken from `Program`'s `OwnerId` and
    /// `StrangerId`, because a static field's initialiser runs in declaration
    /// order and this part's runs first: `CapAgent = OwnerId` would capture the
    /// default nil UUID, the fixture scene would get a presence for the nil id
    /// and every row would answer 401 for a reason no row names.
    static readonly UUID CapAgent = UUID.Parse("00000000-0000-0000-0000-00000000002a");
    /// An agent the cap cases never add, so 140 answers false for it and the
    /// 401 leg is measured rather than argued.
    static readonly UUID CapStranger = UUID.Parse("00000000-0000-0000-0000-00000000002c");

    static readonly FieldInfo CapEnabledField =
        typeof(EstateChangeInfoCapModule).GetField(
            "m_Enabled", BindingFlags.NonPublic | BindingFlags.Instance)
        ?? throw new InvalidOperationException("EstateChangeInfoCapModule has no m_Enabled");

    static readonly FieldInfo CapSceneField =
        typeof(EstateChangeInfoCapModule).GetField(
            "m_scene", BindingFlags.NonPublic | BindingFlags.Instance)
        ?? throw new InvalidOperationException("EstateChangeInfoCapModule has no m_scene");

    /// `OSHttpServer.HttpResponse.DefaultContentType`, the content type the
    /// pin's own HTTP layer writes when a handler leaves the response unset —
    /// which `ProcessRequest` does on every path (136, 142, 148, 160, 195).
    /// Read from the pinned assembly rather than transcribed.
    static readonly FieldInfo CapDefaultContentTypeField =
        typeof(OSHttpServer.HttpResponse)
            .GetField("DefaultContentType", BindingFlags.NonPublic | BindingFlags.Static)
        ?? throw new InvalidOperationException("OSHttpServer.HttpResponse has no DefaultContentType");

    /// The nine `EstateSettings` bits the two handlers write, by their private
    /// field names and in the order `HandleEstateChangeInfo` tests them.
    /// `m_AllowEnviromentOverride` is the column's own spelling (242 in the
    /// `estateflags` group's list, which reads the same field).
    static readonly string[] ChangeFlagFields =
    {
        "m_PublicAccess",            // 2220-2223, bit 0x00008000
        "m_TaxFree",                 // 2226-2229, bit 0x00000020, negated
        "m_AllowEnviromentOverride", // 2231-2234, bit 0x00000200
        "m_AllowDirectTeleport",     // 2236-2239, bit 0x00100000
        "m_DenyAnonymous",           // 2241-2244, bit 0x00800000
        "m_DenyIdentified",          // 2247-2250, bit 0x01000000
        "m_DenyTransacted",          // 2253-2256, bit 0x02000000
        "m_AllowVoice",              // 2258-2261, bit 0x10000000
        "m_DenyMinors",              // 2263-2266, bit 0x40000000
    };

    /// The nine stored bits as one token list. The two `DoDeny` factors are not
    /// folded in here: `DenyAnonymous` and `DenyMinors` fold them on read
    /// (EstateSettings.cs 156-159, 236-239), and the `estateflags` group's two
    /// factor rows already measure that fold. What the write stores is what a
    /// row must show.
    static string ChangeFlagValues(EstateSettings settings)
    {
        var values = new List<string>(ChangeFlagFields.Length);
        foreach (string name in ChangeFlagFields)
            values.Add($"{ShortField(name)}={GetMember(settings, name)}");
        return string.Join(" ", values);
    }

    static string ShortField(string name) => name switch
    {
        "m_PublicAccess" => "public",
        "m_TaxFree" => "taxfree",
        "m_AllowEnviromentOverride" => "env",
        "m_AllowDirectTeleport" => "teleport",
        "m_DenyAnonymous" => "anon",
        "m_DenyIdentified" => "ident",
        "m_DenyTransacted" => "transacted",
        "m_AllowVoice" => "voice",
        "m_DenyMinors" => "minors",
        _ => name,
    };

    /// The three scene-reached interfaces the write goes through, recorded.
    /// Each proxy refuses every member but the one its row measures, the way
    /// `ShowCapture` refuses everything but `Output`.
    sealed class ChangeRecorder
    {
        /// The observable calls in the order they happened: `store` for 2268,
        /// `clear` for 2272's `LandChannel.ClearAllEnvironments()` and
        /// `windlight(1,False)` for 6340.
        public List<string> Order { get; } = new();

        public int Stores;
        public EstateSettings Stored;

        public IEstateDataService EstateData() => InputProxy.For<IEstateDataService>((member, arguments) =>
        {
            if (member == "StoreEstateSettings"
                && arguments is { Length: 1 }
                && arguments[0] is EstateSettings settings)
            {
                Stores++;
                Stored = settings;
                Order.Add("store");
                return null;
            }
            throw new NotSupportedException(member);
        });

        public ILandChannel LandChannel() => InputProxy.For<ILandChannel>((member, arguments) =>
        {
            if (member == "ClearAllEnvironments")
            {
                Order.Add("clear");
                return null;
            }
            throw new NotSupportedException(member);
        });

        public IEnvironmentModule Environment() => InputProxy.For<IEnvironmentModule>((member, arguments) =>
        {
            if (member == "WindlightRefresh" && arguments is { Length: 2 })
            {
                Order.Add($"windlight({arguments[0]},{arguments[1]})");
                return null;
            }
            throw new NotSupportedException(member);
        });
    }

    /// Install the recording stand-ins on one scene and return the recorder.
    /// `Scene.EstateDataService` throws when nothing is installed (Scene.cs
    /// 578-593), so the estate data service is not optional here; the land
    /// channel is a public field on `SceneBase` (156), which is how
    /// `SceneHelpers` installs `TestLandChannel` at 203, and the environment
    /// module goes in through `RegisterModuleInterface` (SceneBase.cs 407).
    ///
    /// The land-channel recording is installed **after** the scene has its
    /// clients: `Scene.NewUserConnection` reaches `LandChannel.GetLandObject`
    /// through `TestLandRestrictions` (Scene.cs 4609) on the way in, and a
    /// recording that refuses every member but `ClearAllEnvironments` would
    /// refuse the arrival. `SceneBase` keeps no removal for a registered module
    /// interface, so a scene that installed one keeps it.
    static ChangeRecorder InstallRecorders(Scene scene)
    {
        var recorder = new ChangeRecorder();
        SetMember(scene, "m_EstateDataService", recorder.EstateData());
        scene.LandChannel = recorder.LandChannel();
        if (scene.RequestModuleInterface<IEnvironmentModule>() is not null)
            throw new InvalidOperationException("the scene started with an environment module");
        scene.RegisterModuleInterface(recorder.Environment());
        if (scene.RequestModuleInterface<IEnvironmentModule>() is null)
            throw new InvalidOperationException("the environment module did not register");
        return recorder;
    }

    /// The cap group's own scene: the estate module behind `RegionLoaded`'s
    /// gate, the permissions module behind 140's, one client present so the
    /// 401 leg has both ends, and the recorders installed after that client
    /// arrived. It is its own scene and not the run's, because the UDP group's
    /// scene has no client and this group's needs one.
    sealed class CapWorld
    {
        public Scene Scene { get; }
        public EstateManagementModule Estate { get; }
        public ChangeRecorder Recorder { get; }

        public CapWorld()
        {
            var helpers = new SceneHelpers();
            Scene = helpers.SetupScene("EstateChangeCapFixture", ChangeRegionId, 1000, 1000);
            var permissions = new OpenSim.Region.CoreModules.World.Permissions.DefaultPermissionsModule();
            permissions.Initialise(new IniConfigSource());
            permissions.AddRegion(Scene);
            var estate = new EstateManagementModule();
            estate.Initialise(new IniConfigSource());
            estate.AddRegion(Scene);
            if (Scene.RequestModuleInterface<IEstateModule>() is not EstateManagementModule)
                throw new InvalidOperationException("EstateManagementModule did not register");
            SceneHelpers.AddScenePresence(Scene, CapAgent);
            Recorder = InstallRecorders(Scene);
        }
    }

    /// One `estatechangeinfo` fire, built the way `FireGetInfo` builds `getinfo`
    /// and with the parameter blocks 11267-11268 reads. `paramCount` sets the
    /// array's length, so the short-packet rows reach the pin's own unguarded
    /// `ParamList[1]` and `ParamList[2]`; unlike `upload filename` (11252-11255)
    /// the `estatechangeinfo` case carries no length test.
    static void FireEstateChangeInfo(
        FloaterHarness harness,
        UUID invoice,
        string parms1,
        string parms2,
        int paramCount)
    {
        var packet = new EstateOwnerMessagePacket();
        packet.AgentData.AgentID = harness.View.AgentId;
        packet.AgentData.SessionID = harness.View.SessionId;
        packet.MethodData.Invoice = invoice;
        packet.MethodData.Method = Utils.StringToBytes("estatechangeinfo");
        var blocks = new EstateOwnerMessagePacket.ParamListBlock[paramCount];
        for (int index = 0; index < paramCount; index++)
            blocks[index] = new EstateOwnerMessagePacket.ParamListBlock();
        if (paramCount > 1)
            blocks[1].Parameter = Utils.StringToBytes(parms1);
        if (paramCount > 2)
            blocks[2].Parameter = Utils.StringToBytes(parms2);
        packet.ParamList = blocks;
        MethodInfo handler = typeof(LLClientView).GetMethod(
            "HandleEstateOwnerMessage", BindingFlags.Static | BindingFlags.NonPublic);
        if (handler == null)
            throw new InvalidOperationException("HandleEstateOwnerMessage was not found");
        handler.Invoke(null, new object[] { harness.View, packet });
    }

    /// The `estatechangeinfo` rows: the gate, the nine bits by position, the
    /// conversion the two parameters ride, the order of the four effects, the
    /// parcel-environment transitions and the one `estateupdateinfo` the
    /// requester gets.
    static void EstateChangeCases(List<string> cases, World world)
    {
        ChangeRecorder recorder = InstallRecorders(world.Scene);
        EstateSettings settings = new();
        world.Scene.RegionInfo.EstateSettings = settings;
        settings.EstateOwner = OwnerId;
        settings.EstateManagers = new[] { ManagerId };
        var covenant = UUID.Parse("00000000-0000-0000-0000-0000000000f3");
        world.Scene.RegionInfo.RegionSettings.Covenant = covenant;
        world.Scene.RegionInfo.RegionSettings.CovenantChangedDateTime = 1764720000;

        // Run one fire and report what it did: the exception a throw leaves,
        // the nine stored bits, the order of the three synchronous effects and
        // the datagram count. Every row below is one of these.
        string Fire(string label, UUID agent, uint parms1, uint parms2, int paramCount = 3)
        {
            recorder.Order.Clear();
            recorder.Stores = 0;
            recorder.Stored = null;
            using var harness = new FloaterHarness(world.Scene, agent, ChangeSession);
            // 2343 subscribes the handler to the client's event; the harness's
            // view is a shell, so the subscription is the oracle's and the
            // method body is the pin's.
            harness.View.OnEstateChangeInfo +=
                (client, invoice, sender, p1, p2) =>
                    world.Estate.HandleEstateChangeInfo(client, invoice, sender, p1, p2);
            string fire = "ok";
            uint? seen1 = null;
            uint? seen2 = null;
            UUID? seenInvoice = null;
            UUID? seenSender = null;
            harness.View.OnEstateChangeInfo += (client, invoice, sender, p1, p2) =>
            {
                seenInvoice = invoice;
                seenSender = sender;
                seen1 = p1;
                seen2 = p2;
            };
            try
            {
                FireEstateChangeInfo(harness, ChangeInvoice, parms1.ToString(), parms2.ToString(), paramCount);
            }
            catch (Exception error)
            {
                Exception cause = error is TargetInvocationException raised
                    ? raised.InnerException ?? error
                    : error;
                fire = $"EX:{cause.GetType().Name}";
            }
            List<byte[]> datagrams = harness.Drain();
            string detail =
                $"fire={fire} event=" +
                (seenInvoice == null
                    ? "none"
                    : $"invoice={seenInvoice} sender={seenSender} p1={seen1} p2={seen2}") +
                $" flags={ChangeFlagValues(settings)}" +
                $" order={(recorder.Order.Count == 0 ? "-" : string.Join(",", recorder.Order))}" +
                $" stores={recorder.Stores} datagrams={datagrams.Count}";
            cases.Add($"estatechange {label} -> {detail}");
            for (int index = 0; index < datagrams.Count; index++)
                RecordChangePacket(cases, label, index, datagrams[index]);
            return detail;
        }

        // The gate at 11265, with `ownerCommand` false as the floater's is.
        cases.Add($"estatechange gate owner -> {world.Scene.Permissions.CanIssueEstateCommand(OwnerId, false)}");
        cases.Add($"estatechange gate manager -> {world.Scene.Permissions.CanIssueEstateCommand(ManagerId, false)}");
        cases.Add($"estatechange gate stranger -> {world.Scene.Permissions.CanIssueEstateCommand(StrangerId, false)}");
        cases.Add($"estatechange gate nil -> {world.Scene.Permissions.CanIssueEstateCommand(UUID.Zero, false)}");

        // The refusal returns at 11271 before the parameters are read, so a
        // stranger's one-block packet does not throw the way the owner's does.
        // That is the difference between 11265 and 11267 and it is measurable.
        Fire("refuse stranger short", StrangerId, 0, 0, 1);
        Fire("refuse nil short", UUID.Zero, 0, 0, 1);
        Fire("refuse stranger", StrangerId, 0x00008000, 0);
        Fire("refuse nil", UUID.Zero, 0x00008000, 0);

        // The nine bits, one at a time, over all thirty-two positions: the nine
        // masks 2220-2266 names, and the twenty-three positions outside them
        // moving nothing. `bit08` is 0x100, the gap between 0x80 and 0x200.
        uint all = 0;
        foreach (int position in Enumerable.Range(0, 32))
        {
            uint mask = 1u << position;
            all |= mask;
            Fire($"bit{position:x2}", OwnerId, mask, 0);
        }
        cases.Add($"estatechange all-bits-word -> {all}");
        Fire("zero", OwnerId, 0, 0);
        Fire("max", OwnerId, uint.MaxValue, 0);
        // The nine masks 2220-2266 tests and their complement. The 32 single-bit
        // rows above are the per-bit claim; these two are the word a viewer's
        // estate panel sends and the word every bit outside the nine arrives as,
        // and the complement is the row that shows a tenth bit moving nothing.
        uint[] masks =
        {
            0x0000_8000, 0x0000_0020, 0x0000_0200, 0x0010_0000, 0x0080_0000,
            0x0100_0000, 0x0200_0000, 0x1000_0000, 0x4000_0000,
        };
        uint nine = 0;
        foreach (uint mask in masks)
            nine |= mask;
        cases.Add($"estatechange nine-word -> {nine}");
        Fire("nine-bits", OwnerId, nine, 0);
        Fire("nine-complement", OwnerId, ~nine, 0);

        // The two parameters. 11268 reads `ParamList[2]` and passes it to 2216,
        // which never reads it: the event row records it and the flags row
        // shows the write ignoring it.
        Fire("parms2 zero", OwnerId, 0, 0);
        Fire("parms2 max", OwnerId, 0, uint.MaxValue);
        Fire("parms2 both", OwnerId, uint.MaxValue, uint.MaxValue);

        // The transaction id the packet writer draws (6700) is the one field no
        // two runs share, so no packet row above carries it. Two fires over one
        // estate measure that it is drawn and that nothing else in the packet
        // moves between them, the way the `floater transaction` rows do for the
        // floater's own five-packet reply.
        {
            recorder.Order.Clear();
            using var harness = new FloaterHarness(world.Scene, OwnerId, ChangeSession);
            harness.View.OnEstateChangeInfo +=
                (client, invoice, sender, p1, p2) =>
                    world.Estate.HandleEstateChangeInfo(client, invoice, sender, p1, p2);
            FireEstateChangeInfo(harness, ChangeInvoice, "0", "0", 3);
            List<byte[]> first = harness.Drain();
            FireEstateChangeInfo(harness, ChangeInvoice, "0", "0", 3);
            List<byte[]> second = harness.Drain();
            var ids = new HashSet<UUID>();
            foreach (byte[] datagram in first.Concat(second))
            {
                if (Decode(datagram) is EstateOwnerMessagePacket packet)
                    ids.Add(packet.AgentData.TransactionID);
            }
            cases.Add(
                $"estatechange transaction fires -> {first.Count} {second.Count} " +
                $"distinct -> {ids.Count} of {first.Count + second.Count}");
        }

        // The short packets. The `estatechangeinfo` case has no length test, so
        // 11267 and 11268 index past the end of the array and the pin throws;
        // the row records which, and the zero-block fire shows the invoice and
        // the method are read before the parameters.
        for (int count = 0; count <= 3; count++)
            Fire($"params {count}", OwnerId, 0x00008000, 7, count);

        // The parcel-environment transitions (2270-2273). The clear needs
        // `lastallowEnvOvr` true, the land channel non-null and the new bit
        // false, so the four combinations of the two reads are the whole
        // condition, and the null land channel is the second conjunct.
        settings.AllowEnvironmentOverride = true;
        Fire("env true to true", OwnerId, 0x00000200, 0);
        Fire("env true to false", OwnerId, 0, 0);
        settings.AllowEnvironmentOverride = false;
        Fire("env false to false", OwnerId, 0, 0);
        Fire("env false to true", OwnerId, 0x00000200, 0);
        ILandChannel saved = world.Scene.LandChannel;
        world.Scene.LandChannel = null;
        settings.AllowEnvironmentOverride = true;
        Fire("env land null", OwnerId, 0, 0);
        world.Scene.LandChannel = saved;

        // The conversion the two parameters ride (11267-11268):
        // `Convert.ToUInt32(Utils.BytesToString(Utils.StringToBytes(text)))`.
        // The Rust port's `u32_from_text` assumes the .NET grammar these rows
        // measure, so the grammar is recorded here rather than argued.
        // The label escapes the whitespace the grammar rows carry, the same
        // codepoints `convert260`'s label escapes, so a row names its input
        // without an invisible character in it.
        string Label(string value) => value
            .Replace("\\", "\\\\")
            .Replace("\t", "\\t")
            .Replace("\n", "\\n")
            .Replace("\r", "\\r")
            .Replace("\u000B", "\\u000B")
            .Replace("\u000C", "\\u000C")
            .Replace("\u0085", "\\u0085")
            .Replace("\u00A0", "\\u00A0")
            .Replace("\u2000", "\\u2000")
            .Replace("\u2003", "\\u2003")
            .Replace("\u3000", "\\u3000");
        foreach (string text in new[]
        {
            "", " ", "0", "1", "5", " 5", "5 ", "\t5", "5\n", "+5", "-0", "-1",
            "5.0", "5.9", "1e3", "1,000", "0x10", "1_000", "(5)", "5d", "5f",
            "4294967295", "4294967296", "99999999999999999999",
            "-4294967296", "abc", "\u00A05", "5\u00A0",
            "\u000B5", "5\u000B", "\u000C5", "\u00855", "\u20005",
            "\u20035", "\u30005", "\r5", "++5", "+-5", "+ 5",
            "-4294967295", "-000000000000000000005",
            "１２３", "١٢٣", "Infinity", "NaN", "5\0", "\05",
        })
        {
            string outcome;
            try
            {
                uint value = Convert.ToUInt32(Utils.BytesToString(Utils.StringToBytes(text)));
                outcome = $"{value}";
            }
            catch (Exception error)
            {
                outcome = $"EX:{error.GetType().Name}";
            }
            cases.Add($"estatechange convert {Label(text)} -> {outcome}");
        }
    }

    /// One captured `estateupdateinfo`: the ten parameters 6710-6720 fills,
    /// with the random transaction id replaced by the `floater` group's
    /// sentinel so the row is the same on every run.
    static void RecordChangePacket(List<string> cases, string label, int index, byte[] datagram)
    {
        Packet decoded;
        try
        {
            decoded = Decode(datagram);
        }
        catch (Exception error)
        {
            cases.Add($"estatechange {label} packet {index} undecoded -> EX:{error.GetType().Name}");
            return;
        }
        if (decoded is not EstateOwnerMessagePacket packet)
        {
            cases.Add($"estatechange {label} packet {index} undecoded -> {decoded.GetType().Name}");
            return;
        }
        // `AgentData.TransactionID` is `UUID.Random()` per packet (6700), the
        // one field no two runs share, so no row here carries it. The
        // `floater transaction` rows already measure that it is drawn, and the
        // row below measures it again for this packet's own writer; what this
        // write changes is the ten parameters 6710-6720 fills. `AgentID` and
        // `SessionID` are not set by 6698-6722 and decode to the nil UUID.
        var parameters = new List<string>();
        foreach (EstateOwnerMessagePacket.ParamListBlock block in packet.ParamList)
            parameters.Add(Describe(block.Parameter));
        cases.Add(
            $"estatechange {label} packet {index} -> " +
            $"method={Escape(Text(packet.MethodData.Method))} " +
            $"invoice={packet.MethodData.Invoice} " +
            $"agent={packet.AgentData.AgentID} session={packet.AgentData.SessionID} " +
            $"params={parameters.Count} {string.Join(" ", parameters)}");
    }

    /// The cap's rows: the registration gate, the four refusals and the write.
    /// Every request goes through the handler the pin registered on a real
    /// `Caps` over a listener that never binds, so 123-130 is measured and not
    /// transcribed.
    static void EstateChangeCapCases(List<string> cases)
    {
        var capWorld = new CapWorld();
        ChangeRecorder recorder = capWorld.Recorder;

        // The registration gate (61-63), one row per config value. The shipped
        // defaults row reads the file the build copied in, where
        // RegionServerDefaults.ini 925 carries the key commented out
        // (`;Cap_EstateChangeInfo = "localhost"  broken on viewers`) beside 924's
        // live `Cap_EstateAccess = "localhost"`: a stock region grants no URL,
        // so the UDP path is what a viewer reaches.
        foreach (string label in new[]
        {
            "shipped-defaults", "missing-section", "missing-key", "empty",
            "localhost", "padded-localhost", "LOCALHOST", "false", "zero",
            "external",
        })
        {
            cases.Add($"estatechangecap registration {label} -> {Registration(label, estateModule: true)}");
        }
        cases.Add(
            $"estatechangecap registration no-estate-module -> {Registration("localhost", estateModule: false)}");

        // One scene, one registered handler, every request through it.
        var source = new IniConfigSource();
        source.AddConfig("ClientStack.LindenCaps").Set("Cap_EstateChangeInfo", "localhost");
        var module = new EstateChangeInfoCapModule();
        module.Initialise(source);
        module.AddRegion(capWorld.Scene);
        module.RegionLoaded(capWorld.Scene);
        if (CapSceneField.GetValue(module) == null)
            throw new InvalidOperationException("the cap module did not attach");
        // The client is already in: `CapWorld` adds it before it installs the
        // recording land channel, because `NewUserConnection` reaches
        // `LandChannel.GetLandObject` through `TestLandRestrictions` (Scene.cs
        // 4609) on the way in and a recording that refuses every member but
        // `ClearAllEnvironments` would refuse the arrival.
        if (!capWorld.Scene.TryGetScenePresence(CapAgent, out OpenSim.Region.Framework.Scenes.ScenePresence _))
            throw new InvalidOperationException("the fixture scene has no client");
        var server = new CapServer();
        var caps = new OpenSim.Framework.Capabilities.Caps(
            server, "127.0.0.1", 9000, "/CAPS/oracle/", CapAgent, "Oracle");
        capWorld.Scene.EventManager.TriggerOnRegisterCaps(CapAgent, caps);
        IDictionary paths = caps.CapsHandlers.GetCapsLocalPaths();
        string path = paths.Contains("EstateChangeInfo")
            ? (string)paths["EstateChangeInfo"]
            : throw new InvalidOperationException("the pin registered no EstateChangeInfo path");
        ISimpleStreamHandler handler = server.Find(path)
            ?? throw new InvalidOperationException("the EstateChangeInfo path is not on the listener");
        cases.Add(
            $"estatechangecap granted -> name=EstateChangeInfo " +
            $"path_is_uuid={path.Length == 37 && path[0] == '/' && UUID.TryParse(path.Substring(1), out _)} " +
            $"listener_has_path={server.Find(path) != null} " +
            $"enabled={(bool)CapEnabledField.GetValue(module)}");

        // One request through the handler the pin registered **for the acting
        // agent**. The registration is per agent and not per request:
        // `RegisterCaps` (123-130) closes over the `agentID` the caps event
        // carried and `ProcessRequest` reads that closure, not the request, so
        // one handler registered for the owner answers 200 for a stranger's body
        // and the 401 leg at 140 is unreachable through it. Each row therefore
        // registers on a listener of its own, the way the estate-access
        // oracle's `Request` does, and the two halves of 140 are recorded
        // beside the status so a 401 names which half refused.
        //
        // `seed` is the `EstateSettings` the row runs against, and `Post` puts
        // the owner and the one manager on it rather than replacing it: the two
        // override loops seed the stored bit their row is about, and a `Post`
        // that installed a fresh settings would quietly discard the seed and
        // leave every `before=true` row measuring the initializer.
        void Post(
            string label,
            string method,
            OSD body,
            UUID acting,
            EstateSettings seed = null,
            bool nullEstate = false)
        {
            recorder.Order.Clear();
            recorder.Stores = 0;
            recorder.Stored = null;
            EstateSettings settings = seed ?? new EstateSettings();
            settings.EstateOwner = OwnerId;
            settings.EstateManagers = new[] { ManagerId };
            capWorld.Scene.RegionInfo.EstateSettings = nullEstate ? null : settings;
            capWorld.Scene.RegionInfo.RegionSettings.Covenant =
                UUID.Parse("00000000-0000-0000-0000-0000000000f3");
            capWorld.Scene.RegionInfo.RegionSettings.CovenantChangedDateTime = 1764720000;
            string gate =
                $"presence={capWorld.Scene.TryGetScenePresence(acting, out OpenSim.Region.Framework.Scenes.ScenePresence probed)} " +
                $"canissue={capWorld.Scene.Permissions.CanIssueEstateCommand(acting, false)}";
            var server = new CapServer();
            var caps = new OpenSim.Framework.Capabilities.Caps(
                server, "127.0.0.1", 9000, "/CAPS/oracle/", acting, "Oracle");
            capWorld.Scene.EventManager.TriggerOnRegisterCaps(acting, caps);
            IDictionary paths = caps.CapsHandlers.GetCapsLocalPaths();
            string rowPath = paths.Contains("EstateChangeInfo")
                ? (string)paths["EstateChangeInfo"]
                : throw new InvalidOperationException(label + ": the pin registered no path");
            ISimpleStreamHandler rowHandler = server.Find(rowPath)
                ?? throw new InvalidOperationException(label + ": the path is not on the listener");
            var response = new TestOSHttpResponse();
            byte[] payload = body == null
                ? Array.Empty<byte>()
                : OSDParser.SerializeLLSDXmlToBytes(body);
            string threw = "none";
            try
            {
                rowHandler.Handle(new CapRequest(method, rowPath, payload), response);
            }
            catch (Exception error)
            {
                threw = error.GetType().Name;
            }
            // The flags are read off the scene and not off `settings`, because
            // 146-150's leg nulls the field and `RegionInfo.EstateSettings`'s
            // getter (RegionInfo.cs 213-221) creates a fresh one on the way
            // back: that row measures the settings the write actually landed on.
            cases.Add(
                $"estatechangecap {label} -> method={method} status={response.StatusCode} {gate} " +
                $"throw={threw} content_type={response.ContentType ?? (string)CapDefaultContentTypeField.GetValue(null)} " +
                $"body_length={response.RawBuffer?.Length ?? 0} " +
                $"flags={ChangeFlagValues(capWorld.Scene.RegionInfo.EstateSettings)} " +
                $"order={(recorder.Order.Count == 0 ? "-" : string.Join(",", recorder.Order))} " +
                $"stores={recorder.Stores}");
        }

        // The full body, with all seven keys and both overrides.
        OSDMap Full(
            bool externallyVisible = true,
            bool allowDirectTeleport = true,
            bool denyAnonymous = true,
            bool denyAgeUnverified = true,
            bool allowVoiceChat = true,
            bool? overridePublicAccess = null,
            bool? overrideEnvironment = null)
        {
            var map = MapOf(
                ("estate_name", OSD.FromString("Ferroan Cap Estate")),
                ("invoice", OSD.FromUUID(ChangeInvoice)),
                ("is_externally_visible", OSD.FromBoolean(externallyVisible)),
                ("allow_direct_teleport", OSD.FromBoolean(allowDirectTeleport)),
                ("deny_anonymous", OSD.FromBoolean(denyAnonymous)),
                ("deny_age_unverified", OSD.FromBoolean(denyAgeUnverified)),
                ("allow_voice_chat", OSD.FromBoolean(allowVoiceChat)));
            if (overridePublicAccess.HasValue)
                map["override_public_access"] = OSD.FromBoolean(overridePublicAccess.Value);
            if (overrideEnvironment.HasValue)
                map["override_environment"] = OSD.FromBoolean(overrideEnvironment.Value);
            return map;
        }

        // 404: 134-138 answers before anything else, so a GET carries no body
        // and no gate.
        Post("get", "GET", null, CapAgent);
        Post("put", "PUT", Full(), CapAgent);
        Post("head", "HEAD", null, CapAgent);

        // 401: 140-144, both halves of the conjunction. The absent presence and
        // the stranger that has none are the first half; the owner without a
        // presence is the same first half, and the owner with one passes it.
        Post("no-presence", "POST", Full(), UUID.Parse("00000000-0000-0000-0000-0000000000f4"));
        Post("stranger", "POST", Full(), CapStranger);
        Post("nil", "POST", Full(), UUID.Zero);
        Post("owner", "POST", Full(), CapAgent);

        // 501: 146-150, after the gate and before the body is read, so a GET is
        // a 404 even with the estate settings null and a malformed body is a
        // 401 even with them null.
        // 501 is **unreachable**, and this is the row that says so. 146-150 asks
        // whether `m_scene.RegionInfo.EstateSettings` is null, and
        // `RegionInfo.EstateSettings`'s getter (RegionInfo.cs 213-221) creates a
        // fresh `EstateSettings` whenever the field is null, so the null the
        // harness writes is gone by the time the handler reads it and the row
        // answers 200 against the settings the getter made. The port keeps a
        // 501 for the states that stand in for it — an unwired frame and an
        // unbound gate — and docs/found/Q716.md records the leg as dead.
        Post("no-estate-settings", "POST", Full(), CapAgent, nullEstate: true);
        Post("no-estate-settings-get", "GET", null, CapAgent, nullEstate: true);

        // 400 from the deserialiser (152-162): an empty body, a body that is
        // not LLSD, and a body that parses to something other than a map.
        Post("empty-body", "POST", null, CapAgent);
        var notAMap = new OSDMap();
        notAMap["estate_name"] = OSD.FromString("x");
        Post("array-body", "POST", MakeArray(OSD.FromInteger(1)), CapAgent);

        // 400 from the read (164-193): each of the seven keys the pin reads
        // before the overrides, one at a time, and the invoice in the three
        // shapes 168 accepts or rejects.
        foreach (string key in new[]
        {
            "estate_name", "invoice", "is_externally_visible", "allow_direct_teleport",
            "deny_anonymous", "deny_age_unverified", "allow_voice_chat",
        })
        {
            OSDMap map = Full();
            map.Remove(key);
            Post($"missing {key}", "POST", map, CapAgent);
        }
        Post("invoice uuid-object", "POST", Full(), CapAgent);
        Post(
            "invoice string",
            "POST",
            MapOf(
                ("estate_name", OSD.FromString("x")),
                ("invoice", OSD.FromString(ChangeInvoice.ToString())),
                ("is_externally_visible", OSD.FromBoolean(true)),
                ("allow_direct_teleport", OSD.FromBoolean(true)),
                ("deny_anonymous", OSD.FromBoolean(true)),
                ("deny_age_unverified", OSD.FromBoolean(true)),
                ("allow_voice_chat", OSD.FromBoolean(true))),
            CapAgent);
        Post(
            "invoice binary",
            "POST",
            MapOf(
                ("estate_name", OSD.FromString("x")),
                ("invoice", OSD.FromBinary(ChangeInvoice.GetBytes())),
                ("is_externally_visible", OSD.FromBoolean(true)),
                ("allow_direct_teleport", OSD.FromBoolean(true)),
                ("deny_anonymous", OSD.FromBoolean(true)),
                ("deny_age_unverified", OSD.FromBoolean(true)),
                ("allow_voice_chat", OSD.FromBoolean(true))),
            CapAgent);
        Post(
            "invoice not-a-uuid",
            "POST",
            MapOf(
                ("estate_name", OSD.FromString("x")),
                ("invoice", OSD.FromString("not-a-uuid")),
                ("is_externally_visible", OSD.FromBoolean(true)),
                ("allow_direct_teleport", OSD.FromBoolean(true)),
                ("deny_anonymous", OSD.FromBoolean(true)),
                ("deny_age_unverified", OSD.FromBoolean(true)),
                ("allow_voice_chat", OSD.FromBoolean(true))),
            CapAgent);

        // The flags, each alone, over the body the 200 rows carry.
        Post("all-true", "POST", Full(), CapAgent);
        Post(
            "all-false",
            "POST",
            Full(false, false, false, false, false),
            CapAgent);
        Post("externally-visible-false", "POST", Full(externallyVisible: false), CapAgent);
        Post("direct-teleport-false", "POST", Full(allowDirectTeleport: false), CapAgent);
        Post("deny-anonymous-false", "POST", Full(denyAnonymous: false), CapAgent);
        Post("deny-age-unverified-false", "POST", Full(denyAgeUnverified: false), CapAgent);
        Post("voice-chat-false", "POST", Full(allowVoiceChat: false), CapAgent);

        // The two overrides (176-184). `override_public_access` is negated at
        // 178 and 180 and stored straight at 2296, so TaxFree ends at the
        // negation of the body's value when the key is present and at the
        // negation of the stored TaxFree when it is not; `override_environment`
        // is not negated at all. Four rows each measure both ends.
        foreach (bool taxFreeBefore in new[] { false, true })
        {
            foreach (bool? present in new bool?[] { null, false, true })
            {
                EstateSettings before = new() { TaxFree = taxFreeBefore };
                Post(
                    $"override-public taxfree-before={taxFreeBefore} present={present?.ToString() ?? "absent"}",
                    "POST",
                    Full(overridePublicAccess: present),
                    CapAgent,
                    before);
            }
        }
        foreach (bool envBefore in new[] { false, true })
        {
            foreach (bool? present in new bool?[] { null, false, true })
            {
                EstateSettings before = new() { AllowEnvironmentOverride = envBefore };
                Post(
                    $"override-environment before={envBefore} present={present?.ToString() ?? "absent"}",
                    "POST",
                    Full(overrideEnvironment: present),
                    CapAgent,
                    before);
            }
        }

        // The cap's own coercions, over every shape the LLSD parser can hand
        // back. Two of the nine reads are discarded — `estate_name`'s
        // `AsString()` (167) and `invoice`'s `AsUUID()` (168) — and the row set
        // is wide on those two because the port's claim is that neither read
        // can throw on any value a body carries, so no body key is a refusal:
        // the seven `missing` rows above answer 200 and each missing boolean
        // lands false. `is_externally_visible` carries the same table, because
        // it is the one read whose value the row can see: `AsBoolean` on every
        // shape, which is the coercion `region_info_write.rs`'s `osd_bool`
        // ports and the `coerce bool` group of this fixture measures directly.
        DateTime date = new(2020, 1, 1, 0, 0, 0, DateTimeKind.Utc);
        foreach ((string key, OSD value, string shape) in new (string, OSD, string)[]
        {
            ("is_externally_visible", OSD.FromBoolean(true), "Boolean"),
            ("is_externally_visible", OSD.FromInteger(0), "Integer0"),
            ("is_externally_visible", OSD.FromInteger(1), "Integer"),
            ("is_externally_visible", OSD.FromString("true"), "String-true"),
            ("is_externally_visible", OSD.FromString("False "), "String-False-space"),
            ("is_externally_visible", OSD.FromString(""), "String-empty"),
            ("is_externally_visible", OSD.FromString("0"), "String-zero"),
            ("is_externally_visible", OSD.FromReal(0.0), "Real-zero"),
            ("is_externally_visible", OSD.FromReal(2.5), "Real"),
            ("is_externally_visible", OSD.FromBinary(new byte[] { 1 }), "Binary"),
            ("is_externally_visible", OSD.FromBinary(Array.Empty<byte>()), "Binary-empty"),
            ("is_externally_visible", OSD.FromUri(new Uri("http://x/")), "Uri"),
            ("is_externally_visible", OSD.FromDate(date), "Date"),
            ("is_externally_visible", MakeArray(), "Array-empty"),
            ("is_externally_visible", MakeArray(OSD.FromInteger(0)), "Array-one"),
            ("is_externally_visible", MapOf(), "Map-empty"),
            ("is_externally_visible", MapOf(("a", OSD.FromInteger(0))), "Map-one"),
            ("deny_age_unverified", OSD.FromInteger(0), "Integer0"),
            ("deny_age_unverified", OSD.FromString("no"), "String-no"),
            ("deny_age_unverified", OSD.FromBinary(new byte[] { 1 }), "Binary"),
            ("allow_voice_chat", OSD.FromString("1"), "String-one"),
            ("allow_voice_chat", OSD.FromInteger(0), "Integer0"),
            ("allow_direct_teleport", OSD.FromString("false"), "String-false"),
            ("deny_anonymous", OSD.FromReal(1.0), "Real-one"),
            ("estate_name", OSD.FromString("x"), "String"),
            ("estate_name", OSD.FromInteger(7), "Integer"),
            ("estate_name", OSD.FromReal(1.5), "Real"),
            ("estate_name", OSD.FromBinary(new byte[] { 1, 2 }), "Binary"),
            ("estate_name", OSD.FromBinary(Array.Empty<byte>()), "Binary-empty"),
            ("estate_name", OSD.FromDate(date), "Date"),
            ("estate_name", OSD.FromUri(new Uri("http://x/")), "Uri"),
            ("estate_name", MakeArray(OSD.FromInteger(1)), "Array"),
            ("estate_name", MapOf(("a", OSD.FromInteger(1))), "Map"),
            ("invoice", OSD.FromUUID(ChangeInvoice), "Uuid"),
            ("invoice", OSD.FromUUID(UUID.Zero), "Uuid-nil"),
            ("invoice", OSD.FromString(ChangeInvoice.ToString()), "String-uuid"),
            ("invoice", OSD.FromString("not-a-uuid"), "String-not-a-uuid"),
            ("invoice", OSD.FromString(""), "String-empty"),
            ("invoice", OSD.FromString("   "), "String-spaces"),
            ("invoice", OSD.FromBinary(ChangeInvoice.GetBytes()), "Binary16"),
            ("invoice", OSD.FromBinary(new byte[] { 1, 2, 3, 4 }), "Binary4"),
            ("invoice", OSD.FromBinary(Array.Empty<byte>()), "Binary-empty"),
            ("invoice", OSD.FromInteger(7), "Integer"),
            ("invoice", OSD.FromReal(1.5), "Real"),
            ("invoice", OSD.FromDate(date), "Date"),
            ("invoice", OSD.FromUri(new Uri("http://x/")), "Uri"),
            ("invoice", MakeArray(OSD.FromInteger(1)), "Array"),
            ("invoice", MapOf(("a", OSD.FromInteger(1))), "Map"),
        })
        {
            OSDMap map = Full();
            map[key] = value;
            Post($"coerce {key} {shape}", "POST", map, CapAgent);
        }
    }

    /// One registration shape: `Initialise` over one config, `AddRegion`,
    /// `RegionLoaded`, then the caps event and the path the pin granted. The
    /// path itself is not recorded — 126 builds it from `UUID.Random()` — only
    /// its shape and its presence on the listener.
    static string Registration(string label, bool estateModule)
    {
        IniConfigSource source;
        string described;
        switch (label)
        {
            case "shipped-defaults":
                source = new IniConfigSource();
                source.Load("data/RegionServerDefaults.ini");
                described = "data/RegionServerDefaults.ini [ClientStack.LindenCaps]";
                break;
            case "missing-section":
                source = new IniConfigSource();
                source.AddConfig("Startup");
                described = "no [ClientStack.LindenCaps] section";
                break;
            case "missing-key":
                source = new IniConfigSource();
                source.AddConfig("ClientStack.LindenCaps").Set("OtherCap", "localhost");
                described = "[ClientStack.LindenCaps] without Cap_EstateChangeInfo";
                break;
            default:
                source = new IniConfigSource();
                source.AddConfig("ClientStack.LindenCaps").Set("Cap_EstateChangeInfo", label switch
                {
                    "empty" => "",
                    "localhost" => "localhost",
                    "padded-localhost" => " localhost",
                    "LOCALHOST" => "LOCALHOST",
                    "false" => "false",
                    "zero" => "0",
                    "external" => "http://grid.example/estatechangeinfo",
                    _ => throw new InvalidOperationException(label),
                });
                described = $"[ClientStack.LindenCaps] Cap_EstateChangeInfo = \"{label}\"";
                break;
        }

        var module = new EstateChangeInfoCapModule();
        string threw = "none";
        try
        {
            module.Initialise(source);
        }
        catch (Exception error)
        {
            threw = error.GetType().FullName ?? error.GetType().Name;
        }
        if (threw != "none")
            return $"config={described} initialise_threw={threw}";

        // A scene of its own, because `RegionLoaded` stands the module down for
        // good when the scene has no estate module (97-102) and the run's scene
        // has one.
        var helpers = new SceneHelpers();
        Scene scene = helpers.SetupScene(
            "EstateChangeRegFixture",
            UUID.Parse("00000000-0000-0000-0000-0000000000f5"),
            1000,
            1000);
        if (estateModule)
        {
            var permissions = new OpenSim.Region.CoreModules.World.Permissions.DefaultPermissionsModule();
            permissions.Initialise(new IniConfigSource());
            permissions.AddRegion(scene);
            var estate = new OpenSim.Region.CoreModules.World.Estate.EstateManagementModule();
            estate.Initialise(new IniConfigSource());
            estate.AddRegion(scene);
        }
        bool enabledAfterInitialise = (bool)CapEnabledField.GetValue(module);
        module.AddRegion(scene);
        bool attached = CapSceneField.GetValue(module) != null;
        module.RegionLoaded(scene);
        bool enabledAfterRegionLoaded = (bool)CapEnabledField.GetValue(module);

        string setting = source.Configs["ClientStack.LindenCaps"]?
            .GetString("Cap_EstateChangeInfo", string.Empty) ?? "<null>";
        var granted = new List<string>();
        if (enabledAfterRegionLoaded && attached)
        {
            var server = new CapServer();
            var caps = new OpenSim.Framework.Capabilities.Caps(
                server, "127.0.0.1", 9000, "/CAPS/oracle/", CapAgent, "Oracle");
            scene.EventManager.TriggerOnRegisterCaps(CapAgent, caps);
            IDictionary paths = caps.CapsHandlers.GetCapsLocalPaths();
            if (paths.Contains("EstateChangeInfo"))
            {
                string path = (string)paths["EstateChangeInfo"];
                granted.Add(
                    $"path_is_uuid={path.Length == 37 && path[0] == '/' && UUID.TryParse(path.Substring(1), out _)} " +
                    $"listener_has_path={server.Find(path) != null}");
            }
        }
        return
            $"config={described} setting={Escape(setting)} " +
            $"enabled={enabledAfterInitialise} attached={attached} " +
            $"enabled_after_region_loaded={enabledAfterRegionLoaded} " +
            $"granted={(granted.Count == 0 ? "none" : string.Join(" ", granted))}";
    }

    /// A listener that never binds. It exposes its simple handlers by path, as
    /// the estate-access oracle's does.
    sealed class CapServer : BaseHttpServer
    {
        public CapServer()
            : base(9000) { }

        public ISimpleStreamHandler Find(string path) =>
            m_simpleStreamHandlers.TryGetValue(path, out ISimpleStreamHandler handler) ? handler : null;
    }

    /// Enough of `IOSHttpRequest` for the capability handler: 134 reads
    /// `HttpMethod` and 155 reads `InputStream`, and nothing else.
    sealed class CapRequest : IOSHttpRequest
    {
        public CapRequest(string method, string path, byte[] body)
        {
            HttpMethod = method;
            InputStream = new MemoryStream(body);
            RawUrl = path;
            UriPath = path;
            Url = new Uri("http://127.0.0.1:9000" + path);
            RemoteIPEndPoint = new IPEndPoint(IPAddress.Loopback, 9);
        }

        public string[] AcceptTypes { get; } = Array.Empty<string>();
        public Encoding ContentEncoding { get; } = Encoding.UTF8;
        public long ContentLength => InputStream.Length;
        public long ContentLength64 => ContentLength;
        public string ContentType { get; } = "text/html";
        public bool HasEntityBody => ContentLength > 0;
        public NameValueCollection Headers { get; } = new NameValueCollection();
        public string HttpMethod { get; }
        public Stream InputStream { get; }
        public bool IsSecured => false;
        public bool KeepAlive => false;
        public NameValueCollection QueryString { get; } = new NameValueCollection();
        public Hashtable Query { get; } = new Hashtable();
        public HashSet<string> QueryFlags { get; } = new HashSet<string>();
        public Dictionary<string, string> QueryAsDictionary { get; } = new Dictionary<string, string>();
        public string RawUrl { get; }
        public IPEndPoint RemoteIPEndPoint { get; }
        public IPEndPoint LocalIPEndPoint { get; } = new IPEndPoint(IPAddress.Loopback, 9000);
        public Uri Url { get; }
        public string UriPath { get; }
        public string UserAgent { get; } = "region-write-oracle";
        public double ArrivalTS => 0;
    }
}