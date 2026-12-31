// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The Q753 group chat session oracle (P5.23c). `generate` writes
// `fixtures/group-chat/session.json`; `verify` rebuilds the same document
// and compares it byte for byte, so a pin move moves the fixture instead of
// passing quietly. The closing evidence for the row compares against this
// compiled pinned C#, never a Ferroan round trip.
//
// What is recorded, and why each half is the pin's:
//
//   gate    GroupsMessagingModule.Initialise (83-127) over nine shapes of
//           the [Groups] section, reading back the three private fields it
//           leaves — m_groupMessagingEnabled, m_debugEnabled and
//           m_messageOnlineAgentsOnly — plus the module's Name. The
//           online-only flag is hardcoded true at 108 on every shape that
//           reaches it, and the debug flag reads MessagingDebugEnabled
//           falling back to DebugMessagingEnabled at 122.
//   cases   The two event-queue messages the pin's own session start path
//           writes, as bytes: ChatterBoxSessionStartReply, built by
//           ChatterBoxSessionStartReplyViaCaps (729-750) through
//           EventQueueGetModule.BuildEvent (583-590) and
//           OSDParser.SerializeLLSDInnerXmlString, and
//           ChatterBoxSessionAgentListUpdates, built by the queue module's
//           own handler (232-257) through StartEvent (48-56),
//           EndEventToBytes (68-73) and LLSDxmlEncode2. The start path is
//           OnInstantMessage (649-725), which the pin reaches only from
//           OnMakeRootAgent's subscription at 445 and whose SessionGroupStart
//           block is 659-682; the rig drives it, and
//           the tracking-only SessionAdd (13) and SessionDrop (18)
//           dialogs, by reflection over the real module instance. Each row
//           records what the connector proxy was actually asked
//           (connector_calls) and the tracking dictionaries the pin's
//           AgentInvited/AgentDropped left behind (tracked), so a reader
//           can see the rig answered nothing the module never asked for.
//
// The rig runs the pin's real Initialise, AddRegion and RegionLoaded over a
// bare FixtureScene, so the pin itself sets m_groupData from the scene; no
// private field of the module is written by the rig. The queue is the pin's
// EventQueueGetModule, primed through its private TryGetQueue (170-187) —
// the tools/iar-oracle recipe — because Enqueue's own GetQueue answers null
// for an avatar with no queue and the module's catch drops the event. The
// queue module's AddRegion is not run: it adds two MainConsole commands
// without a null guard, and MainConsole.Instance is null in a bare process.

using System.Diagnostics;
using System.Globalization;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Nini.Config;
using OpenMetaverse;
using OpenSim.Framework;
using OpenSim.Groups;
using OpenSim.Region.ClientStack.LindenCaps;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Services.Interfaces;

namespace Ferroan.GroupChatOracle;

public static class Program
{
    static readonly JsonSerializerOptions Json = new() { WriteIndented = true };

    const string Fixture = "session.json";

    // The fixed ids every case runs on, of the rig's own choosing. No id in
    // this recording is minted, so two generations agree byte for byte.
    static readonly UUID AgentA = UUID.Parse("75300001-0000-4000-8000-000000000001");
    static readonly UUID AgentB = UUID.Parse("75300001-0000-4000-8000-000000000002");
    static readonly UUID AgentC = UUID.Parse("75300001-0000-4000-8000-000000000003");
    static readonly UUID GroupX = UUID.Parse("75300002-0000-4000-8000-000000000001");
    static readonly UUID RegionId = UUID.Parse("75300003-0000-4000-8000-000000000001");

    // Two regions that are not the rig's, for the members 389-411 forwards to.
    // 398 reads PresenceInfo.RegionID off the presence answer and 399-402 dedups
    // the hand-offs on it, so a row about the forward has to say which region each
    // member is on. Neither id resolves to an address anywhere in this recording:
    // the address is the outbound transport MessageTransferModule's own
    // SendGridInstantMessageViaXMLRPC (183) reaches for, and the rig has neither
    // a GridService nor a client, so 410's hand-off is where the row stops.
    static readonly UUID RegionNorth = UUID.Parse("75300004-0000-4000-8000-000000000001");
    static readonly UUID RegionSouth = UUID.Parse("75300004-0000-4000-8000-000000000002");

    // The powers bit 372 reads off GetGroupMembers' answer, and the two names
    // of the same bit. The rig never writes a mask of its own choosing: the
    // fan-out rows give a member JoinChat or 0, and 372's test decides.
    static readonly ulong JoinChatBit = (ulong)GroupPowers.JoinChat;

    // The viewer's own values on the line Q754's fan-out rows drive. None of
    // them is minted per run: 326-344 and the delivery at 584 pass every one
    // of them through untouched, so a row records what the pin left on the
    // message rather than what the clock or the rig happened to produce. The
    // timestamp is the one a viewer's own line carries — GridInstantMessage's
    // copy constructor (55-72) stamps it only when asked to, and neither 326-344
    // nor 584 asks.
    const string LineMessage = "hello";
    const string LineSenderName = "Test Sender";
    const uint LineTimestamp = 1234567890;
    const uint LineParentEstateId = 1;
    const byte LineOffline = 0;

    // The name the rig's connector answers for every group, and the name the
    // recorded start reply carries as session_name.
    const string GroupName = "Chatter Group One";

    const string StartReplyEvent = "ChatterBoxSessionStartReply";
    const string AgentListEvent = "ChatterBoxSessionAgentListUpdates";

    // The invitation's method and its name disagree on one letter: the pin's
    // handler is `ChatterboxInvitation` (EventQueueGetHandlers.cs 214) and the
    // name it writes into the element at 219 is `ChatterBoxInvitation`, capital
    // B. A fixture records the name, so the capital is the one that matters here,
    // and `EventName` reads it back out of the bytes for the same reason.
    const string InvitationEvent = "ChatterBoxInvitation";

    // What the run did, for the fixture's own header: the real module
    // lifecycle, reflection into the two private dialog handlers, and the
    // TryGetQueue-primed queue. The README carries the why.
    const string Rig =
        "in-process: the pin's GroupsMessagingModule over a bare FixtureScene; "
        + "Initialise, AddRegion and RegionLoaded ran for real, so the pin itself set "
        + "m_groupData from the scene; the private OnInstantMessage and "
        + "ProcessMessageFromGroupSession were driven by reflection over one module, "
        + "scene and EventQueueGetModule instance, in the order the cases are listed; "
        + "the avatar's queue was primed through the event queue module's private "
        + "TryGetQueue; the fanout rows each run on their own module, scene, "
        + "connector, presence service and seated presences, because the pin's "
        + "tracking dictionaries and its m_usersOnlineCache outlive one line and "
        + "a row that inherited the last row's state would record a fan-out the "
        + "pin did not perform";

    // ------------------------------------------------------------- pin members

    static readonly FieldInfo ModuleEnabledField =
        typeof(GroupsMessagingModule).GetField("m_groupMessagingEnabled", BindingFlags.NonPublic | BindingFlags.Instance)
        ?? throw new InvalidOperationException("GroupsMessagingModule has no m_groupMessagingEnabled");

    static readonly FieldInfo DebugField =
        typeof(GroupsMessagingModule).GetField("m_debugEnabled", BindingFlags.NonPublic | BindingFlags.Instance)
        ?? throw new InvalidOperationException("GroupsMessagingModule has no m_debugEnabled");

    static readonly FieldInfo OnlineOnlyField =
        typeof(GroupsMessagingModule).GetField("m_messageOnlineAgentsOnly", BindingFlags.NonPublic | BindingFlags.Instance)
        ?? throw new InvalidOperationException("GroupsMessagingModule has no m_messageOnlineAgentsOnly");

    static readonly FieldInfo GroupDataField =
        typeof(GroupsMessagingModule).GetField("m_groupData", BindingFlags.NonPublic | BindingFlags.Instance)
        ?? throw new InvalidOperationException("GroupsMessagingModule has no m_groupData");

    static readonly FieldInfo InvitedField =
        typeof(GroupsMessagingModule).GetField("m_groupsAgentsInvitedToChatSession", BindingFlags.NonPublic | BindingFlags.Instance)
        ?? throw new InvalidOperationException("GroupsMessagingModule has no m_groupsAgentsInvitedToChatSession");

    static readonly FieldInfo DroppedField =
        typeof(GroupsMessagingModule).GetField("m_groupsAgentsDroppedFromChatSession", BindingFlags.NonPublic | BindingFlags.Instance)
        ?? throw new InvalidOperationException("GroupsMessagingModule has no m_groupsAgentsDroppedFromChatSession");

    // The private dialog handler the pin reaches only from OnMakeRootAgent's
    // subscription at 445.
    static readonly MethodInfo OnInstantMessage =
        typeof(GroupsMessagingModule).GetMethod("OnInstantMessage", BindingFlags.Instance | BindingFlags.NonPublic)
        ?? throw new InvalidOperationException("GroupsMessagingModule has no private OnInstantMessage");

    // The scene graph's presence map, the one dictionary Scene.GetScenePresence
    // (5725-5728) reads and GetActiveClient (774-809) reaches through it. The
    // rig seats a presence by putting one in it, because the map's only writer
    // is protected internal and needs a physics scene behind it.
    static readonly FieldInfo PresenceMapField =
        typeof(SceneGraph).GetField("m_scenePresenceMap", BindingFlags.NonPublic | BindingFlags.Instance)
        ?? throw new InvalidOperationException("SceneGraph has no m_scenePresenceMap");

    // The grid-path handler that carries SessionAdd, SessionDrop and the
    // first-line row's SessionSend; the private start path above reads
    // SessionGroupStart (15) and none of those three.
    static readonly MethodInfo ProcessMessage =
        typeof(GroupsMessagingModule).GetMethod("ProcessMessageFromGroupSession", BindingFlags.Instance | BindingFlags.NonPublic)
        ?? throw new InvalidOperationException("GroupsMessagingModule has no private ProcessMessageFromGroupSession");

    // Always returns a valid queue for the avatar — the tools/iar-oracle
    // recipe, and the only way to make the pin's Enqueue store instead of
    // drop (Enqueue's GetQueue answers null for an unknown avatar).
    static readonly MethodInfo TryGetQueue =
        typeof(EventQueueGetModule).GetMethod("TryGetQueue", BindingFlags.Instance | BindingFlags.NonPublic)
        ?? throw new InvalidOperationException("EventQueueGetModule has no private TryGetQueue");

    public static int Main(string[] args)
    {
        // The recording is defined at the invariant culture, as
        // tools/dynamic-texture-oracle forces: every recorded string here is
        // ASCII, and the forcing keeps a host locale out of the fixture.
        CultureInfo.DefaultThreadCurrentCulture = CultureInfo.InvariantCulture;
        CultureInfo.DefaultThreadCurrentUICulture = CultureInfo.InvariantCulture;
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        CultureInfo.CurrentUICulture = CultureInfo.InvariantCulture;

        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine("usage: GroupChatOracle generate|verify <fixtures-dir> --revision <40 hex>");
            return 2;
        }

        string mismatch = ReferenceMismatch(args[3]);
        if (mismatch != null)
        {
            Console.Error.WriteLine("group-chat: " + mismatch);
            return 2;
        }

        // The argument is resolved once, before the working directory moves,
        // as tools/dynamic-texture-blend-oracle notes.
        string directory = Path.GetFullPath(args[1]);
        Directory.SetCurrentDirectory(AppContext.BaseDirectory);
        Directory.CreateDirectory(directory);

        JsonObject document;
        try
        {
            document = Build(args[3]);
        }
        catch (Exception error)
        {
            Console.Error.WriteLine("group-chat: " + error);
            return 1;
        }

        string text = document.ToJsonString(Json).ReplaceLineEndings("\n") + "\n";
        int gateCount = document["gate"]?.AsArray().Count ?? 0;
        int caseCount = document["cases"]?.AsArray().Count ?? 0;
        int fanoutCount = document["fanout"]?.AsArray().Count ?? 0;
        string path = Path.Combine(directory, Fixture);

        if (args[0] == "generate")
        {
            File.WriteAllText(path, text);
            Console.WriteLine(
                $"group-chat: {gateCount} gate rows, {caseCount} case rows, {fanoutCount} fan-out rows, "
                + $"{text.Length} bytes");
            return 0;
        }

        if (!File.Exists(path))
        {
            Console.Error.WriteLine($"group-chat: missing fixture {path}");
            return 1;
        }
        if (File.ReadAllText(path).ReplaceLineEndings("\n") != text)
        {
            Console.Error.WriteLine("group-chat: fixture differs from the pinned observation");
            return 1;
        }
        Console.WriteLine(
            $"group-chat: {gateCount} gate rows, {caseCount} case rows and {fanoutCount} fan-out rows "
            + $"match at {args[3]}");
        return 0;
    }

    // ------------------------------------------------------- revision binding

    /// <summary>
    /// Why the revision the caller named is not the one this observation was
    /// built from, or <see langword="null"/> when it is. The three bindings —
    /// the assembly's FerroanRef metadata, the pin docs/REFERENCES.md records
    /// through tools/oracle-pins, and that checkout's own HEAD — are the
    /// tools/dynamic-texture-blend-oracle pattern: a manual run cannot write
    /// a fixture under a pin it was not built at.
    /// </summary>
    static string ReferenceMismatch(string revision)
    {
        string root = typeof(Program).Assembly
            .GetCustomAttributes<AssemblyMetadataAttribute>()
            .FirstOrDefault(attribute => attribute.Key == "FerroanRef")?.Value;
        if (string.IsNullOrEmpty(root))
        {
            return "the assembly carries no FerroanRef metadata; build it from the project, not a copied output";
        }
        if (!Path.IsPathFullyQualified(root))
        {
            return $"the reference root {root} is not an absolute path";
        }
        string pin;
        try
        {
            pin = ReferencePins.Revision("OpenSim-Tranquillity");
        }
        catch (Exception error)
        {
            return error.Message;
        }
        if (revision != pin)
        {
            return $"--revision {revision} is not the pin docs/REFERENCES.md records for OpenSim-Tranquillity, {pin}";
        }
        string checkout = Path.Combine(root, "OpenSim-Tranquillity");
        if (!Directory.Exists(checkout))
        {
            return $"the reference root names no OpenSim-Tranquillity checkout at {checkout}";
        }
        string head = Git(checkout, "rev-parse", "HEAD");
        if (head == null)
        {
            return $"could not read the revision of {checkout}";
        }
        return head == pin
            ? null
            : $"{checkout} is at {head}, so the sources compiled are not the pin {pin} this fixture would be labelled with";
    }

    static string Git(string directory, params string[] arguments)
    {
        try
        {
            var start = new ProcessStartInfo("git", arguments)
            {
                WorkingDirectory = directory,
                RedirectStandardOutput = true,
                RedirectStandardError = true,
                UseShellExecute = false,
            };
            using var process = Process.Start(start);
            if (process == null)
            {
                return null;
            }
            string output = process.StandardOutput.ReadToEnd();
            process.WaitForExit();
            return process.ExitCode == 0 ? output.Trim() : null;
        }
        catch (Exception)
        {
            return null;
        }
    }

    // ------------------------------------------------------------- the record

    static JsonObject Build(string revision)
    {
        string moduleName = new GroupsMessagingModule().Name;
        if (string.IsNullOrEmpty(moduleName))
            throw new InvalidOperationException("GroupsMessagingModule.Name is empty");

        return new JsonObject
        {
            ["pin"] = revision,
            ["module_name"] = moduleName,
            ["rig"] = Rig,
            ["gate"] = Gate(moduleName),
            ["cases"] = RunCases(moduleName),
            ["fanout"] = RunFanout(moduleName),
        };
    }

    /// <summary>
    /// One gate row's shape of the [Groups] section.
    /// <see cref="PinNameMarker"/> sets the section's MessagingModule to the
    /// module's own Name, read from the pin at run time, so a pin that renamed
    /// the module moves the record instead of silently gating itself off.
    /// </summary>
    const string PinNameMarker = "{pin name}";

    sealed record GateSpec(
        string Label,
        bool Section,
        bool? Enabled,
        string MessagingModule,
        bool? MessagingEnabled,
        bool? DebugMessagingEnabled,
        bool? MessagingDebugEnabled);

    static readonly GateSpec[] GateSpecs =
    {
        new("no section", false, null, null, null, null, null),
        new("section, no keys", true, null, null, null, null, null),
        new("enabled false", true, false, PinNameMarker, null, null, null),
        new("other messaging module", true, true, "Groups Messaging Module", null, null, null),
        new("enabled, defaults", true, true, PinNameMarker, null, null, null),
        new("messaging disabled", true, true, PinNameMarker, false, null, null),
        new("debug via MessagingDebugEnabled", true, true, PinNameMarker, true, null, true),
        new("debug via DebugMessagingEnabled", true, true, PinNameMarker, true, true, null),
        new("MessagingDebugEnabled wins over DebugMessagingEnabled", true, true, PinNameMarker, true, true, false),
    };

    /// <summary>
    /// The nine gate rows: <c>Initialise</c> (83-127) over each shape, with
    /// the three private fields it leaves read back by reflection. The row's
    /// <c>messaging_module</c> says whether the section named this module as
    /// its MessagingModule; an absent key and a wrong one both answer false,
    /// which is also how <c>Initialise</c> reads them (93-94).
    /// </summary>
    static JsonArray Gate(string moduleName)
    {
        var rows = new JsonArray();
        foreach (GateSpec spec in GateSpecs)
        {
            var module = new GroupsMessagingModule();
            string configured = spec.MessagingModule == PinNameMarker ? moduleName : spec.MessagingModule;

            var config = new IniConfigSource();
            if (spec.Section)
            {
                IConfig groups = config.AddConfig("Groups");
                if (spec.Enabled is bool enabled)
                    groups.Set("Enabled", enabled ? "true" : "false");
                if (configured != null)
                    groups.Set("MessagingModule", configured);
                if (spec.MessagingEnabled is bool messagingEnabled)
                    groups.Set("MessagingEnabled", messagingEnabled ? "true" : "false");
                if (spec.DebugMessagingEnabled is bool debugMessagingEnabled)
                    groups.Set("DebugMessagingEnabled", debugMessagingEnabled ? "true" : "false");
                if (spec.MessagingDebugEnabled is bool messagingDebugEnabled)
                    groups.Set("MessagingDebugEnabled", messagingDebugEnabled ? "true" : "false");
            }

            module.Initialise(config);

            rows.Add(new JsonObject
            {
                ["label"] = spec.Label,
                ["section"] = spec.Section,
                ["enabled"] = spec.Enabled,
                ["messaging_module"] = spec.Section && configured == moduleName,
                ["messaging_enabled"] = spec.MessagingEnabled,
                ["debug_messaging_enabled"] = spec.DebugMessagingEnabled,
                ["messaging_debug_enabled"] = spec.MessagingDebugEnabled,
                ["module_enabled"] = (bool)ModuleEnabledField.GetValue(module),
                ["debug_enabled"] = (bool)DebugField.GetValue(module),
                ["online_only"] = (bool)OnlineOnlyField.GetValue(module),
            });
        }
        return rows;
    }

    /// <summary>
    /// The six case rows, one narrative over one module, one scene and one
    /// event queue instance, in the order listed: the queue is drained after
    /// each case and <c>tracked</c> is the state the case left. The first two
    /// rows drive the start path (OnInstantMessage, dialog 15); the middle
    /// two drive the grid path's tracking dialogs (ProcessMessageFromGroupSession,
    /// SessionAdd 13 and SessionDrop 18); the fifth drives the start path again
    /// after the drop, which is the only case where the drop is observable —
    /// AgentInvitedToGroupChatSession (851-865) removes the agent from the
    /// dropped list on every start. The sixth drives the grid path's SessionSend
    /// (17) at a member the five above never invited, which is the only row that
    /// reaches the event queue from that branch and therefore the only one that
    /// records the invitation; it runs last so that seating its recipient and
    /// inviting it changes no row above it.
    /// </summary>
    static JsonArray RunCases(string moduleName)
    {
        var rows = new JsonArray();

        // Qualified because System.Globalization also names a RegionInfo, and
        // the culture forcing in Main imports that namespace.
        var info = new OpenSim.Framework.RegionInfo
        {
            RegionName = "Fixture",
            RegionID = RegionId
        };
        var scene = new FixtureScene(info, new IniConfigSource());

        // The pin's own event queue: BuildEvent (583-590) and
        // ChatterBoxSessionAgentListUpdates (232-257) are its methods, and
        // the module reaches it through the scene's IEventQueue registration.
        // Its AddRegion (78-104) is not run — it adds two MainConsole commands
        // at 86 and 97 without a null guard, and MainConsole.Instance is null
        // in a bare process — so the instance is registered on the scene
        // directly, as tools/iar-oracle registers the same module.
        var queue = new EventQueueGetModule();
        scene.RegisterModuleInterface<IEventQueue>(queue);

        // The three interfaces RegionLoaded (152-191) asks the scene for.
        // The connector answers the start path's two reads and records every
        // call; the other two are never reached on these paths and throw by
        // name if a case ever reaches one.
        var groupData = new GroupDataRig();
        scene.RegisterModuleInterface<IGroupsServicesConnector>(groupData.Proxy());
        scene.RegisterModuleInterface<IMessageTransferModule>(InputProxy.For<IMessageTransferModule>(
            (method, _) => throw new InvalidOperationException($"unexpected IMessageTransferModule.{method}")));
        scene.RegisterModuleInterface<IUserManagement>(InputProxy.For<IUserManagement>(
            (method, _) => throw new InvalidOperationException($"unexpected IUserManagement.{method}")));

        var module = new GroupsMessagingModule();
        var config = new IniConfigSource();
        IConfig groups = config.AddConfig("Groups");
        groups.Set("Enabled", "true");
        groups.Set("MessagingModule", moduleName);
        groups.Set("MessagingEnabled", "true");
        module.Initialise(config);
        module.AddRegion(scene);
        module.RegionLoaded(scene);

        // The pin kept the module: RegionLoaded found all three interfaces,
        // so it did not call RemoveRegion (which unregisters
        // IGroupsMessagingModule and drops the scene from m_sceneList), and
        // m_groupData is the rig's connector, set by the pin itself.
        if (scene.RequestModuleInterface<IGroupsMessagingModule>() != module)
            throw new InvalidOperationException(
                "GroupsMessagingModule did not survive RegionLoaded on the fixture scene: "
                + "the pin called RemoveRegion, so the rig is missing an interface RegionLoaded asks for");
        if (GroupDataField.GetValue(module) == null)
            throw new InvalidOperationException("GroupsMessagingModule.m_groupData is null after RegionLoaded");

        // The client the start path reads: Scene and AgentId, and nothing
        // else on these paths. Every other member throws by name.
        var client = InputProxy.For<IClientAPI>((method, _) => method switch
        {
            "get_Scene" => scene,
            "get_AgentId" => AgentA,
            _ => throw new InvalidOperationException($"unexpected IClientAPI.{method}"),
        });

        // The queue the pin's Enqueue stores into, primed before the first
        // case: TryGetQueue (170-187) always returns a valid queue. Without
        // the prime, Enqueue's GetQueue (195-201) answers null, the
        // null-queue warning reads m_scene.Name — null in this rig — and the
        // module's own catch drops the event, leaving the row's queued list
        // empty and the record meaningless.
        Queue<byte[]> agentQueue = (Queue<byte[]>)TryGetQueue.Invoke(queue, [AgentA]);
        agentQueue.Clear();

        rows.Add(Start(rows.Count, "start, member may chat", module, client, agentQueue, groupData, AgentA, GroupX, true));
        rows.Add(Start(rows.Count, "start, member may not chat", module, client, agentQueue, groupData, AgentA, GroupX, false));
        rows.Add(Grid(rows.Count, "session add", module, agentQueue, groupData, AgentB, GroupX, InstantMessageDialog.SessionAdd));
        rows.Add(Grid(rows.Count, "session drop", module, agentQueue, groupData, AgentA, GroupX, InstantMessageDialog.SessionDrop));
        rows.Add(Start(rows.Count, "start again after drop", module, client, agentQueue, groupData, AgentA, GroupX, true));
        rows.Add(FirstLine(rows.Count, "first line to a member who has not opened the session",
            module, scene, queue, agentQueue, groupData, AgentA, AgentC, GroupX));

        return rows;
    }

    /// <summary>
    /// One start-path row: OnInstantMessage over a SessionGroupStart (15)
    /// message whose imSessionID carries the group. The rig's connector
    /// answers the group record and the membership for this case; the pin's
    /// own code builds and enqueues both events.
    /// </summary>
    static JsonObject Start(int index, string label, GroupsMessagingModule module, IClientAPI client,
        Queue<byte[]> queue, GroupDataRig rig, UUID agent, UUID group, bool joinChat)
    {
        rig.Calls.Clear();
        rig.JoinChat = joinChat;

        var im = new GridInstantMessage
        {
            dialog = (byte)InstantMessageDialog.SessionGroupStart,
            fromAgentID = agent.Guid,
            toAgentID = agent.Guid,
            imSessionID = group.Guid,
            fromGroup = false,
        };
        Invoke(OnInstantMessage, module, client, im);

        // The rig's sanity checks, not assertions about the pin. When the
        // member may chat, the pin's start path queues both events (672, 679),
        // and an empty queue means the prime failed or Enqueue dropped them.
        // When the member may not chat, the pin's whole enqueue block
        // (670-679) sits behind the MayChat gate at 668, so an empty queue is
        // the recorded answer;
        // events here would mean the rig's JoinChat flag never reached the
        // connector or MayChat stopped reading it.
        if (joinChat && queue.Count == 0)
            throw new InvalidOperationException(
                $"case {index} ({label}): the pin's session start queued nothing — the rig's queue "
                + "was not primed, or the pin's Enqueue dropped the events");
        if (!joinChat && queue.Count != 0)
            throw new InvalidOperationException(
                $"case {index} ({label}): the pin queued {queue.Count} event(s) for a member who may "
                + "not chat — the rig's JoinChat flag never reached the connector, or MayChat changed");

        return Row(index, label, (byte)InstantMessageDialog.SessionGroupStart, agent, agent, group,
            joinChat, module, queue, rig.Calls);
    }

    /// <summary>
    /// One grid-path row: ProcessMessageFromGroupSession over a SessionAdd
    /// (13) or SessionDrop (18) message. Neither branch reads the client,
    /// enqueues anything or touches the connector — they move the tracking
    /// dictionaries only — so the row's queued list and connector_calls are
    /// whatever the run left, and <c>tracked</c> is the observation. The
    /// message's toAgentID is recorded as the row's to_agent; the pin's
    /// SessionAdd and SessionDrop branches never use it — only the SessionSend
    /// branch reads it, and of the rows built here only [`FirstLine`] drives
    /// that branch, passing its own recipient and checking the pin enqueued to
    /// that agent. Q754's fan-out rows do, but through SendMessageToGroup's own
    /// call at 418 and not through this row, so a row's to_agent stays what the
    /// rig passed and not what the fan-out last wrote at 386.
    /// </summary>
    static JsonObject Grid(int index, string label, GroupsMessagingModule module,
        Queue<byte[]> queue, GroupDataRig rig, UUID agent, UUID group, InstantMessageDialog dialog)
    {
        rig.Calls.Clear();

        var im = new GridInstantMessage
        {
            dialog = (byte)dialog,
            fromAgentID = agent.Guid,
            toAgentID = AgentA.Guid,
            imSessionID = group.Guid,
            fromGroup = false,
        };
        Invoke(ProcessMessage, module, im);

        return Row(index, label, (byte)dialog, agent, AgentA, group, false, module, queue, rig.Calls);
    }

    /// <summary>
    /// One first-line row: ProcessMessageFromGroupSession over a SessionSend
    /// (17) message at a member none of the five rows above invited. 579 asks
    /// whether the recipient has been invited into this session, 582 answers no
    /// by calling AddAgentToSession (599-643), and that is the only path on
    /// either narrative that reaches the event queue from the grid side: 603
    /// invites the agent, 605 finds their client, 608 reads the group record for
    /// the name and the bucket, 616 asks the scene for the event queue, 619-635
    /// enqueue the invitation carrying the line's own text and fields, and
    /// 637-639 enqueue the member list for the same agent. 615's comment is the
    /// pin's own reason for there being no separate delivery — the invitation
    /// sends the message too — so 584's SendInstantMessage never runs on this row
    /// and the row's <c>delivered</c> list stays empty while <c>queued</c> holds
    /// both events, in that order.
    ///
    /// The recipient is seated for the row alone, which is what 571 and 605 ask
    /// the scene for, and its queue is primed through the same TryGetQueue the
    /// start rows use: Enqueue (231-256) stores through GetQueue (195-201), which
    /// answers null for an avatar it has never seen, and an unprimed recipient
    /// would record a null-queue warning and an empty list instead of the two
    /// events. The sender is AgentA, whose queue the cases above primed and
    /// drained, and the row checks that queue is still empty afterwards, because
    /// 229 and 639 both name the recipient and anything in the sender's queue
    /// would be an event this row does not record.
    ///
    /// <c>line</c> is the message as the pin received it, snapshotted before the
    /// run, and every field of the invitation at 619-635 is read off it: the
    /// text, the sender's name, the dialog, the timestamp, the offline flag, the
    /// estate parent, the position, the transaction id (imSessionID) and
    /// fromGroup. The bucket is not one of them — 634 passes the group name's own
    /// bytes, not the viewer's — and <c>join_chat</c> is the rig's connector
    /// answer, which this path never reads: the power gates are 372's in
    /// SendMessageToGroup and 668's in the start path, and 579-584 asks neither.
    /// The row records a member who holds JoinChat because the finding it
    /// witnesses is about a member who does.
    /// </summary>
    static JsonObject FirstLine(int index, string label, GroupsMessagingModule module, FixtureScene scene,
        EventQueueGetModule events, Queue<byte[]> senderQueue, GroupDataRig rig, UUID sender, UUID agent,
        UUID group)
    {
        rig.Calls.Clear();

        // 571 and 605 both ask the scene for a live client for the recipient, and
        // the rig's client records any SendInstantMessage the pin made at 584, so
        // the row can show there was none.
        var delivered = new List<JsonObject>();
        DeliveryRig client = new(agent, scene, delivered);
        Seat(scene, agent, client.Client);

        // The queue the pin's Enqueue stores into for the recipient. TryGetQueue
        // (170-187) always answers a valid queue and registers it.
        Queue<byte[]> queue = (Queue<byte[]>)TryGetQueue.Invoke(events, [agent]);
        queue.Clear();
        senderQueue.Clear();

        var im = new GridInstantMessage
        {
            dialog = (byte)InstantMessageDialog.SessionSend,
            fromAgentID = sender.Guid,
            fromAgentName = LineSenderName,
            toAgentID = agent.Guid,
            imSessionID = group.Guid,
            fromGroup = false,
            message = LineMessage,
            offline = LineOffline,
            // X carries a fraction on purpose, and the reason is the encoder and
            // not the value. 183 passes this `Vector3` to
            // `LLSDxmlEncode2.AddElem`, whose `Vector3` overload writes each
            // component with that component's own `ToString` under the invariant
            // culture: a `Single`'s general format, the shortest text that reads
            // back as the same single and not as the same double. 96.1f prints
            // `<real>96.1</real>`. 128.015625f exercises the round-half-to-even
            // tie rule: both 128.01562 and 128.01563 read back as the same single,
            // and Pin10 selects the even-ending form.
            Position = new Vector3(96.1f, 128.015625f, 20),
            binaryBucket = Array.Empty<byte>(),
            ParentEstateID = LineParentEstateId,
            RegionID = Guid.Empty,
            timestamp = LineTimestamp,
        };

        // Snapshotted before the run, the way Delivery's own comment asks. This
        // branch does not overwrite toAgentID — that is 386's, inside
        // SendMessageToGroup's member loop — so the snapshot and the message are
        // one line either way, and reading it before the run cannot depend on
        // what the run did to it.
        JsonObject line = Delivery(im);
        Invoke(ProcessMessage, module, im);

        // The rig's sanity checks, not assertions about the pin. 619-635 and
        // 637-639 queue exactly two events for an agent 582 found uninvited and
        // seated, and both name that agent.
        if (queue.Count != 2)
            throw new InvalidOperationException(
                $"case {index} ({label}): the pin queued {queue.Count} event(s) for a member who has not "
                + "opened the session — 619-635 queues the invitation and 637-639 the member list");
        if (senderQueue.Count != 0)
            throw new InvalidOperationException(
                $"case {index} ({label}): the pin queued {senderQueue.Count} event(s) for the sender, and "
                + "229 and 639 both name the recipient");
        if (delivered.Count != 0)
            throw new InvalidOperationException(
                $"case {index} ({label}): the pin sent {delivered.Count} instant message(s) at 584 beside "
                + "the invitation, which 615's comment says the invitation replaces");

        JsonObject row = Row(index, label, (byte)InstantMessageDialog.SessionSend, sender, agent, group, true,
            module, queue, rig.Calls);

        // The order the row records is the pin's: the invitation carrying the
        // text (229), then the member list (639). Read back out of the row, so
        // the check is on what the fixture carries and not on what the rig meant
        // to carry.
        JsonArray queued = (JsonArray)row["queued"];
        string first = (queued[0] as JsonObject)?["message"]?.GetValue<string>();
        string second = (queued[1] as JsonObject)?["message"]?.GetValue<string>();
        if (first != InvitationEvent || second != AgentListEvent)
            throw new InvalidOperationException(
                $"case {index} ({label}): the pin queued {first ?? "nothing"} and then {second ?? "nothing"}, "
                + $"not {InvitationEvent} and then {AgentListEvent}");

        row["line"] = line;
        return row;
    }

    /// <summary>
    /// One queue's events, drained in the order the pin enqueued them and each
    /// named by the name the pin wrote into its bytes rather than by its place in
    /// the list. <c>toAgent</c> is the agent that queue belongs to: the pin's
    /// Enqueue (EventQueueGetModule.cs 231-256) stores into the queue the avatar
    /// id it was called with names, and every driver passes the queue of the
    /// agent its own row records as <c>to_agent</c> — the rig's client answers
    /// AgentId with AgentA on the start rows, and the first-line row's two events
    /// both name the recipient (229 and 639).
    /// </summary>
    static JsonArray Queued(Queue<byte[]> queue, UUID toAgent)
    {
        var queued = new JsonArray();
        while (queue.Count > 0)
        {
            byte[] bytes = queue.Dequeue();
            queued.Add(new JsonObject
            {
                ["to_agent"] = toAgent.ToString(),
                ["message"] = EventName(bytes),
                ["bytes_base64"] = Convert.ToBase64String(bytes),
            });
        }
        return queued;
    }

    static JsonObject Row(int index, string label, byte dialog, UUID fromAgent, UUID toAgent, UUID group,
        bool joinChat, GroupsMessagingModule module, Queue<byte[]> queue, List<string> calls)
    {
        var queued = Queued(queue, toAgent);

        var callList = new JsonArray();
        foreach (string call in calls)
            callList.Add(JsonValue.Create(call));

        return new JsonObject
        {
            ["label"] = label,
            ["dialog"] = dialog,
            ["from_agent"] = fromAgent.ToString(),
            ["to_agent"] = toAgent.ToString(),
            ["group"] = group.ToString(),
            ["group_name"] = GroupName,
            ["join_chat"] = joinChat,
            ["queued"] = queued,
            ["tracked"] = Tracked(module),
            ["connector_calls"] = callList,
        };
    }

    /// <summary>
    /// The event a queued byte array is: the name the pin wrote into it,
    /// read back out of the bytes rather than assumed from the order. The
    /// three names cannot contain one another, so a byte array naming two,
    /// or none, is a rig fault and throws.
    /// </summary>
    static string EventName(byte[] bytes)
    {
        string text = Encoding.UTF8.GetString(bytes);
        string found = null;
        foreach (string name in new[] { InvitationEvent, StartReplyEvent, AgentListEvent })
        {
            if (!text.Contains(name, StringComparison.Ordinal))
                continue;
            if (found != null)
                throw new InvalidOperationException("one enqueued event's bytes name two events");
            found = name;
        }
        return found ?? throw new InvalidOperationException("an enqueued event's bytes name no event this row records");
    }

    /// <summary>
    /// The two tracking dictionaries the pin's AgentInvited and AgentDropped
    /// left behind, as group-ordered maps of agent lists in list order.
    /// </summary>
    static JsonObject Tracked(GroupsMessagingModule module)
    {
        var invited = (Dictionary<UUID, List<string>>)InvitedField.GetValue(module);
        var dropped = (Dictionary<UUID, List<string>>)DroppedField.GetValue(module);
        return new JsonObject
        {
            ["invited"] = TrackedMap(invited),
            ["dropped"] = TrackedMap(dropped),
        };
    }

    static JsonObject TrackedMap(Dictionary<UUID, List<string>> source)
    {
        var map = new JsonObject();
        foreach (UUID group in source.Keys.OrderBy(key => key.ToString(), StringComparer.Ordinal))
        {
            var agents = new JsonArray();
            foreach (string agent in source[group])
                agents.Add(JsonValue.Create(agent));
            map[group.ToString()] = agents;
        }
        return map;
    }

    // --------------------------------------------- the fan-out, Q754 (P5.23g)
    // and the grid forward at 389-411, Q755 (P5.23h)

    /// <summary>
    /// One member of the fan-out rows' group, and the five facts the pin decides
    /// about them separately. <c>Powers</c> is what 372 reads off
    /// <c>GetGroupMembers</c>' answer; <c>Online</c> is what 312's presence ask
    /// says and 316-319 filters on; <c>Seated</c> is whether 388's
    /// <c>GetActiveClient</c> finds them in this region at all; <c>Dropped</c>
    /// is 377-384's; and <c>Region</c> is the <c>PresenceInfo.RegionID</c> the
    /// rig's row carries, which is what 398 reads and 399-402 dedups the
    /// hand-offs on.
    ///
    /// Online and Seated are different facts on a grid, and Q754's five rows kept
    /// them equal by seating every online member — which is why their
    /// <c>grid_forwards</c> is empty on all five, and why the check that used to
    /// throw on any forward was a check on the rig's seating and not on the pin.
    /// The comment here said such a member "never reaches 388, because 319 has
    /// already dropped them", and that is wrong. 316-319 filters on the presence
    /// answer alone, so a member the presence service says is online survives it
    /// whatever this scene holds; <c>GetActiveClient</c> (774-809) reads the
    /// scene's presence map and nothing else, so it answers null for that member
    /// and they reach 389-411. That is the forward's whole reason to exist, and
    /// Q755's two rows mark a member online and unseated for it.
    /// </summary>
    sealed record FanoutMember(
        UUID Agent,
        ulong Powers,
        bool Online,
        bool Seated,
        bool Invited,
        bool Dropped,
        UUID Region);

    /// <summary>
    /// One fan-out row. <c>SenderMayChat</c> is 713-718's <c>MayChat</c> over
    /// the sender — the gate the pin's own
    /// <c>ASessionSendFromANonMemberIsDropped</c> and
    /// <c>ASessionSendFromAMemberWithoutJoinChatIsDropped</c> assert. Every row
    /// sends from <c>AgentA</c>, who is <c>Members[0]</c>.
    /// </summary>
    sealed record FanoutSpec(string Label, bool SenderMayChat, FanoutMember[] Members);

    static readonly FanoutSpec[] FanoutSpecs =
    {
        new(
            "every online member is reached and the sender first",
            true,
            new[]
            {
                new FanoutMember(AgentA, JoinChatBit, true, true, true, false, RegionId),
                new FanoutMember(AgentB, JoinChatBit, true, true, true, false, RegionId),
                new FanoutMember(AgentC, JoinChatBit, true, true, true, false, RegionId),
            }),
        new(
            "a member whose roles lack JoinChat is skipped",
            true,
            new[]
            {
                new FanoutMember(AgentA, JoinChatBit, true, true, true, false, RegionId),
                new FanoutMember(AgentB, 0UL, true, true, true, false, RegionId),
                new FanoutMember(AgentC, JoinChatBit, true, true, true, false, RegionId),
            }),
        new(
            "a member who dropped the session is skipped",
            true,
            new[]
            {
                new FanoutMember(AgentA, JoinChatBit, true, true, true, false, RegionId),
                new FanoutMember(AgentB, JoinChatBit, true, true, true, true, RegionId),
                new FanoutMember(AgentC, JoinChatBit, true, true, true, false, RegionId),
            }),
        new(
            "an offline member is not sent",
            true,
            new[]
            {
                new FanoutMember(AgentA, JoinChatBit, true, true, true, false, RegionId),
                new FanoutMember(AgentB, JoinChatBit, false, false, true, false, RegionId),
                new FanoutMember(AgentC, JoinChatBit, true, true, true, false, RegionId),
            }),
        // The sender holds no JoinChat in 298's list either, and is not invited:
        // 713-718 refuses before 721 runs, so the row records a sender the store
        // gave no right to and this line did not put into the session. The
        // agreement check in `Fanout` holds the two reads to each other, because
        // one store answers both and a rig whose two answers disagree records a
        // fan-out no store could produce.
        new(
            "a sender who may not chat delivers nothing",
            false,
            new[]
            {
                new FanoutMember(AgentA, 0UL, true, true, false, false, RegionId),
                new FanoutMember(AgentB, JoinChatBit, true, true, true, false, RegionId),
            }),
        // Q755's two rows, and the only ones that mark a member online and not
        // seated. The sender is seated on both, because 328-332 stamps the line's
        // RegionID off GetActiveClient(fromAgentID) and a sender this scene does
        // not have would leave the viewer's own region id on every recipient's
        // copy. Both members the loop reaches are on a region this one is not, so
        // 388 answers null for each and 389-411 runs.
        //
        // The first is the dedup's row: two members, one region, and 399-402's
        // list means the second is not handed a second copy. The second is the
        // count's row: two regions, two hand-offs, and the order they go in is
        // 350's loop order and not the order the regions were named.
        new(
            "two members on one other region are forwarded once",
            true,
            new[]
            {
                new FanoutMember(AgentA, JoinChatBit, true, true, true, false, RegionId),
                new FanoutMember(AgentB, JoinChatBit, true, false, true, false, RegionNorth),
                new FanoutMember(AgentC, JoinChatBit, true, false, true, false, RegionNorth),
            }),
        new(
            "two members on two other regions are forwarded twice",
            true,
            new[]
            {
                new FanoutMember(AgentA, JoinChatBit, true, true, true, false, RegionId),
                new FanoutMember(AgentB, JoinChatBit, true, false, true, false, RegionNorth),
                new FanoutMember(AgentC, JoinChatBit, true, false, true, false, RegionSouth),
            }),
    };

    /// <summary>
    /// The fan-out rows: <c>OnInstantMessage</c> over a <c>SessionSend</c> (17)
    /// message whose <c>imSessionID</c> carries the group, which 713-718 gates on
    /// the sender's own membership and 723 hands to <c>SendMessageToGroup</c>
    /// (289-427). Each row runs on its own scene, module, connector, presence
    /// service and seated presences, so no row inherits the last row's tracking
    /// dictionaries or its <c>m_usersOnlineCache</c> entry.
    /// </summary>
    static JsonArray RunFanout(string moduleName)
    {
        var rows = new JsonArray();
        int index = 0;
        foreach (FanoutSpec spec in FanoutSpecs)
            rows.Add(Fanout(index++, spec, moduleName));
        return rows;
    }

    static JsonObject Fanout(int index, FanoutSpec spec, string moduleName)
    {
        string label = spec.Label;

        // Qualified because System.Globalization also names a RegionInfo, as
        // RunCases notes.
        var info = new OpenSim.Framework.RegionInfo
        {
            RegionName = "Fixture",
            RegionID = RegionId
        };
        var scene = new FixtureScene(info, new IniConfigSource());

        var queue = new EventQueueGetModule();
        scene.RegisterModuleInterface<IEventQueue>(queue);

        // The connector answers the three reads the fan-out makes: 298's member
        // list, 336's group record for the bucket, and 263's membership for the
        // sender's MayChat. No row's path reaches the event queue, so the queue
        // instance is registered only because RegionLoaded's shape asks the
        // scene for its interfaces.
        var groupData = new GroupDataRig();
        foreach (FanoutMember member in spec.Members)
        {
            groupData.Members.Add(new GroupMembersData
            {
                AgentID = member.Agent,
                AgentPowers = member.Powers,
            });
        }
        if (!spec.SenderMayChat)
            groupData.NoMembership = spec.Members[0].Agent;
        // 298's member list and 263's membership for the sender are two reads of
        // one store, and the two gates read a different one of them each: 713-718
        // asks the sender's membership, and 372 asks every member's powers from
        // the list. A row whose sender holds JoinChat in one read and not the
        // other records a fan-out no store could answer, so the rig refuses it
        // here rather than recording it.
        bool senderListed = (spec.Members[0].Powers & JoinChatBit) != 0;
        if (senderListed != spec.SenderMayChat)
            throw new InvalidOperationException(
                $"row {index} ({label}): 298's list gives the sender JoinChat {senderListed} and "
                + $"713-718 answers {spec.SenderMayChat}, so the two reads of one store disagree");
        scene.RegisterModuleInterface<IGroupsServicesConnector>(groupData.Proxy());

        // The transfer module 410 grid-forwards through. RegionLoaded (169-172)
        // refuses the region without one. Q754's five rows seat every online
        // member, so 388 answers non-null for all of them and this records nothing
        // on any of them — which is the row's answer, and is recorded as
        // grid_forwards rather than left implied by a proxy that throws. Q755's
        // two rows mark members online and unseated, so this records what the pin
        // actually handed over.
        var transfer = new TransferRig();
        scene.RegisterModuleInterface<IMessageTransferModule>(transfer.Proxy());

        // The presence service 312 asks. RegionLoaded (189-190) reads
        // scene.PresenceService, which resolves through
        // RequestModuleInterface<IPresenceService>, so registering it here is
        // what makes m_presenceService the rig and not null — and a null there
        // would throw at 312 rather than record a fan-out without one.
        var presence = new PresenceRig();
        foreach (FanoutMember member in spec.Members.Where(member => member.Online))
            presence.Online.Add(member.Agent.ToString(), member.Region);
        scene.RegisterModuleInterface<IPresenceService>(presence.Proxy());

        scene.RegisterModuleInterface<IUserManagement>(InputProxy.For<IUserManagement>(
            (method, _) => throw new InvalidOperationException($"unexpected IUserManagement.{method}")));

        // Every seated agent gets one recording client, seated as their
        // presence's ControllingClient. The sender is seated too: 328-332 stamps
        // im.RegionID from GetActiveClient(fromAgentID).Scene.RegionInfo, and a
        // sender this scene does not have leaves the viewer's own RegionID on
        // the line every recipient receives.
        var delivered = new List<JsonObject>();
        var clients = new Dictionary<UUID, DeliveryRig>();
        foreach (FanoutMember member in spec.Members)
        {
            if (!member.Seated)
                continue;
            DeliveryRig client = new(member.Agent, scene, delivered);
            clients[member.Agent] = client;
            Seat(scene, member.Agent, client.Client);
        }
        if (!clients.TryGetValue(spec.Members[0].Agent, out DeliveryRig sender))
            throw new InvalidOperationException(
                $"row {index} ({label}): the sender is not seated, so 341-344 has nobody to deliver to");

        var module = new GroupsMessagingModule();
        var config = new IniConfigSource();
        IConfig groups = config.AddConfig("Groups");
        groups.Set("Enabled", "true");
        groups.Set("MessagingModule", moduleName);
        groups.Set("MessagingEnabled", "true");
        module.Initialise(config);
        module.AddRegion(scene);
        module.RegionLoaded(scene);

        if (scene.RequestModuleInterface<IGroupsMessagingModule>() != module)
            throw new InvalidOperationException(
                $"row {index} ({label}): GroupsMessagingModule did not survive RegionLoaded on the "
                + "fixture scene, so the rig is missing an interface RegionLoaded asks for");
        if (GroupDataField.GetValue(module) == null)
            throw new InvalidOperationException(
                $"row {index} ({label}): GroupsMessagingModule.m_groupData is null after RegionLoaded");

        // The session state the pin's own SessionAdd (13) and SessionDrop (18)
        // branches leave, set through the two public methods those branches call
        // (851-865 and 839-849). Q753's rows record those two dialogs already;
        // driving them again here would record the same fact twice and would
        // make a fan-out row's starting state depend on the row above it.
        foreach (FanoutMember member in spec.Members)
        {
            if (member.Invited)
                module.AgentInvitedToGroupChatSession(member.Agent.ToString(), GroupX);
            if (member.Dropped)
                module.AgentDroppedFromGroupChatSession(member.Agent.ToString(), GroupX);
        }

        groupData.Calls.Clear();
        delivered.Clear();

        var im = new GridInstantMessage
        {
            dialog = (byte)InstantMessageDialog.SessionSend,
            fromAgentID = spec.Members[0].Agent.Guid,
            fromAgentName = LineSenderName,
            // The viewer's own toAgentID: the pin's test sends the session id
            // here, and 344 overwrites it with the sender's own id before the
            // first delivery, which is what makes the row witness 341-344 rather
            // than assume it.
            toAgentID = GroupX.Guid,
            imSessionID = GroupX.Guid,
            fromGroup = false,
            message = LineMessage,
            offline = LineOffline,
            Position = new Vector3(96, 128, 20),
            binaryBucket = Array.Empty<byte>(),
            ParentEstateID = LineParentEstateId,
            RegionID = Guid.Empty,
            timestamp = LineTimestamp,
        };
        Invoke(OnInstantMessage, module, sender.Client, im);

        // The rig's sanity checks, not assertions about the pin. 341-344 hands
        // the sender's own line to ProcessMessageFromGroupSession before the
        // member loop runs and the sender is seated, so a row whose sender may
        // chat always delivers at least once and always asks presence exactly
        // once (312, on a module whose cache is empty). A sender 713-718
        // refuses never reaches 723, so nothing is delivered and presence is
        // never asked.
        if (spec.SenderMayChat)
        {
            if (delivered.Count == 0)
                throw new InvalidOperationException(
                    $"row {index} ({label}): the pin delivered nothing to a seated sender — the rig's "
                    + "seating or its recording failed");
            if (presence.Asks.Count != 1)
                throw new InvalidOperationException(
                    $"row {index} ({label}): 312 asked presence {presence.Asks.Count} time(s), not once");
        }
        else if (delivered.Count != 0 || presence.Asks.Count != 0)
        {
            throw new InvalidOperationException(
                $"row {index} ({label}): 713-718 refused the sender, yet the pin delivered "
                + $"{delivered.Count} line(s) and asked presence {presence.Asks.Count} time(s)");
        }
        // The rig's check on the forward, and not an assertion about the pin: every
        // line 410 handed over must be addressed to a member this row marks online
        // and unseated, because 388's GetActiveClient (774-809) reads the scene's
        // presence map and answers null for exactly those. A forward to a seated
        // member would mean the rig's seating failed; a forward to an offline one
        // would mean 316-319 did not filter. What the check does *not* re-derive is
        // 394-403's dedup: the count and the order are the pin's answer and the
        // fixture carries them, with each member's region recorded beside them so a
        // reader can see what the dedup read.
        foreach (JsonObject forward in transfer.Forwards)
        {
            string to = forward["to_agent"]?.GetValue<string>() ?? "";
            // Spelled as a scan and not as a `FirstOrDefault` into a nullable,
            // because this project compiles outside a `#nullable` context and
            // the annotation draws CS8632. `seated` starts true so a forward to
            // an agent the row does not list fails here rather than passing as
            // one 388 answered null for.
            bool listed = false;
            bool online = false;
            bool seated = true;
            foreach (FanoutMember member in spec.Members)
            {
                if (member.Agent.ToString() != to)
                    continue;
                listed = true;
                online = member.Online;
                seated = member.Seated;
            }
            if (!listed || !online || seated)
                throw new InvalidOperationException(
                    $"row {index} ({label}): the pin grid-forwarded a line at 389-411 to {to}, which "
                    + $"this row marks listed={listed} online={online} and seated={seated}, so 388 "
                    + "should not have answered null for them");
        }

        var members = new JsonArray();
        foreach (FanoutMember member in spec.Members)
        {
            members.Add(new JsonObject
            {
                ["agent"] = member.Agent.ToString(),
                ["powers"] = (long)member.Powers,
                ["online"] = member.Online,
                ["seated"] = member.Seated,
                ["invited"] = member.Invited,
                ["dropped"] = member.Dropped,
                // What 398 reads off the presence row for this member, and 399-402
                // dedups on. Recorded for every member and not only for the ones
                // the loop reaches: an offline member's row never comes back from
                // 312, and the rig's answer for them is the region they would have
                // been on had it.
                ["region"] = member.Region.ToString(),
            });
        }

        var asks = new JsonArray();
        foreach (string[] ask in presence.Asks)
        {
            var ids = new JsonArray();
            foreach (string id in ask)
                ids.Add(JsonValue.Create(id));
            asks.Add(ids);
        }

        var calls = new JsonArray();
        foreach (string call in groupData.Calls)
            calls.Add(JsonValue.Create(call));

        var forwards = new JsonArray();
        foreach (JsonObject forward in transfer.Forwards)
            forwards.Add(forward);

        var lines = new JsonArray();
        foreach (JsonObject line in delivered)
            lines.Add(line);

        return new JsonObject
        {
            ["label"] = label,
            ["dialog"] = (byte)InstantMessageDialog.SessionSend,
            ["sender"] = spec.Members[0].Agent.ToString(),
            ["group"] = GroupX.ToString(),
            ["group_name"] = GroupName,
            ["sender_may_chat"] = spec.SenderMayChat,
            ["members"] = members,
            ["presence_asks"] = asks,
            ["connector_calls"] = calls,
            ["grid_forwards"] = forwards,
            ["delivered"] = lines,
            ["tracked"] = Tracked(module),
        };
    }

    /// <summary>
    /// One delivery, snapshotted at the call. The pin hands every recipient the
    /// same mutable <see cref="GridInstantMessage"/> and overwrites
    /// <c>toAgentID</c> at 386 on each turn of the loop, so a row that kept the
    /// reference would record the last recipient's id against every delivery.
    /// Every field below is one the pin either stamped (326-339, 343-344, 386)
    /// or passed through from the viewer's own line untouched.
    /// </summary>
    static JsonObject Delivery(GridInstantMessage im) => new()
    {
        ["to_agent"] = im.toAgentID.ToString(),
        ["from_agent"] = im.fromAgentID.ToString(),
        ["from_agent_name"] = im.fromAgentName,
        ["dialog"] = im.dialog,
        ["im_session_id"] = im.imSessionID.ToString(),
        ["from_group"] = im.fromGroup,
        ["message"] = im.message,
        ["offline"] = im.offline,
        ["position"] = JsonSerializer.SerializeToNode(
            new[] { im.Position.X, im.Position.Y, im.Position.Z }),
        ["binary_bucket_base64"] = Convert.ToBase64String(im.binaryBucket),
        ["parent_estate_id"] = (long)im.ParentEstateID,
        ["region_id"] = im.RegionID.ToString(),
        ["timestamp"] = (long)im.timestamp,
    };

    /// <summary>
    /// One grid forward, snapshotted at 410's call. Twelve of the fields below
    /// are the ones 409's copy constructor takes from the line it was handed
    /// (<c>GridInstantMessage.cs</c> 55-72), recorded the way
    /// <see cref="Delivery"/> records a local delivery, so a reader can put the
    /// two side by side and see that the forward is the same line.
    ///
    /// The timestamp is the one field that cannot be recorded. 409 passes
    /// <c>true</c> for <c>addTimestamp</c>, so 70-71 throws the line's own stamp
    /// away and puts <c>(uint)Util.UnixTimeSinceEpoch()</c> in its place: a value
    /// this run minted, which the next run of the same pin will differ from. A
    /// fixture carrying it would not verify against a second run. What the rig
    /// records instead is the fact 405-411 rests on — that the forward carries a
    /// stamp which is <em>not</em> the viewer's — checked against
    /// <see cref="LineTimestamp"/> here, so a pin that stopped re-stamping fails
    /// the run rather than recording a fixture that only looks right.
    ///
    /// <c>to_root_only</c> is the one key that is not a field of the message: it
    /// is 410's third argument, recorded beside the message because "hand this to
    /// the sender" and "hand this to the sender, root region alone" are different
    /// asks of it.
    /// </summary>
    static JsonObject GridForward(GridInstantMessage im, uint lineTimestamp, bool rootOnly)
    {
        JsonObject forward = Delivery(im);
        forward.Remove("timestamp");
        if (im.timestamp == lineTimestamp)
            throw new InvalidOperationException(
                "the pin grid-forwarded a line still carrying the viewer's own timestamp, so 409's copy "
                + "constructor did not re-stamp it (GridInstantMessage.cs 70-71)");
        forward["timestamp_restamped"] = true;
        forward["to_root_only"] = rootOnly;
        return forward;
    }

    static void Invoke(MethodInfo method, object instance, params object[] args)
    {
        try
        {
            method.Invoke(instance, args);
        }
        catch (TargetInvocationException error) when (error.InnerException != null)
        {
            throw error.InnerException;
        }
    }

    // ------------------------------------------------------------------- rig

    /// <summary>
    /// The scene the module runs over: the light rig
    /// tools/environment-module-oracle uses — a bare RegionInfo and an empty
    /// config behind the GetConfig override — which Scene's constructor and
    /// AddRegion's EventManager subscriptions accept as they are.
    /// </summary>
    sealed class FixtureScene(OpenSim.Framework.RegionInfo info, IConfigSource config) : Scene(info)
    {
        protected override IConfigSource GetConfig() => config;
    }

    /// <summary>
    /// The DispatchProxy helper tools/environment-module-oracle uses: every
    /// member arrives under its name, and the closure answers or throws by
    /// name, so a case that reaches a member the rig does not answer fails
    /// the run instead of answering something the pin would not.
    /// </summary>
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

    /// <summary>
    /// The rig's IGroupsServicesConnector: it records every method the pin's
    /// module actually asked for, in call order, and answers the reads the two
    /// narratives make — GetGroupRecord with the group,
    /// GetAgentGroupMembership with or without the JoinChat power the case
    /// sets, and, for the fan-out rows only, GetGroupMembers with the case's
    /// member list. Every other member throws by name: no row's path reaches
    /// one, and a pin move that made either path ask for another read would
    /// fail the run rather than answer a default.
    /// </summary>
    sealed class GroupDataRig
    {
        public readonly List<string> Calls = new();
        public bool JoinChat = true;

        /// <summary>
        /// 298's answer for the fan-out rows, in the order the store gave it:
        /// 311's ConvertAll and 350's loop both walk it as it stands, so the
        /// order a row records is the order this list holds. The Q753 rows leave
        /// it empty and never ask.
        /// </summary>
        public readonly List<GroupMembersData> Members = new();

        /// <summary>
        /// The one agent 263's GetAgentGroupMembership answers nothing for,
        /// which is 713-718's and 668's refusal. UUID.Zero — the default —
        /// refuses nobody, so a row that means to refuse sets it.
        /// </summary>
        public UUID NoMembership = UUID.Zero;

        public IGroupsServicesConnector Proxy() => InputProxy.For<IGroupsServicesConnector>((method, args) =>
        {
            Calls.Add(method);
            switch (method)
            {
                case "GetGroupRecord":
                    return new ExtendedGroupRecord
                    {
                        GroupID = (UUID)args[1],
                        GroupName = GroupName,
                    };
                case "GetGroupMembers":
                    return Members;
                case "GetAgentGroupMembership":
                    if ((string)args[1] == NoMembership.ToString())
                        return null;
                    return new ExtendedGroupMembershipData
                    {
                        GroupID = (UUID)args[2],
                        GroupName = GroupName,
                        GroupPowers = JoinChat ? (ulong)GroupPowers.JoinChat : 0UL,
                    };
                default:
                    throw new InvalidOperationException($"unexpected IGroupsServicesConnector.{method}");
            }
        });
    }

    /// <summary>
    /// The rig's IPresenceService: 312's GetAgents and nothing else, since no
    /// other path on either narrative reaches it. It records the ids 311's
    /// ConvertAll produced — the whole of the ask, in order — and answers one
    /// PresenceInfo per id the case marked online, keyed the way 315-316 reads
    /// it (UserID) and carrying the region that case seated it on. That region
    /// id is what 393-401's per-region dedup reads, so it is per member and not
    /// the rig's own: a row with two members on one other region records one
    /// forward, and a row with them on two records two. Every other member
    /// throws by name.
    /// </summary>
    sealed class PresenceRig
    {
        public readonly List<string[]> Asks = new();

        /// <summary>Agent id to the region the case seated them on.</summary>
        public readonly Dictionary<string, UUID> Online = new();

        public IPresenceService Proxy() => InputProxy.For<IPresenceService>((method, args) =>
        {
            if (method != "GetAgents")
                throw new InvalidOperationException($"unexpected IPresenceService.{method}");
            string[] ids = (string[])args[0];
            Asks.Add(ids);
            var online = new List<OpenSim.Services.Interfaces.PresenceInfo>();
            foreach (string id in ids)
            {
                if (Online.TryGetValue(id, out UUID region))
                    online.Add(new OpenSim.Services.Interfaces.PresenceInfo { UserID = id, RegionID = region });
            }
            return online.ToArray();
        });
    }

    /// <summary>
    /// The rig's IMessageTransferModule: 410's grid forward and nothing else.
    /// RegionLoaded (169-172) refuses the region without one. It records every
    /// message 410 hands over, field for field, in the order the loop produced
    /// them; the row's answer is <c>grid_forwards</c>, which used to be a list
    /// of agent ids and is now the messages themselves.
    /// </summary>
    sealed class TransferRig
    {
        public readonly List<JsonObject> Forwards = new();

        public IMessageTransferModule Proxy() => InputProxy.For<IMessageTransferModule>((method, args) =>
        {
            if (method != "SendInstantMessage")
                throw new InvalidOperationException($"unexpected IMessageTransferModule.{method}");
            // Three arguments and not two: the interface declares
            // `SendInstantMessage(GridInstantMessage, MessageResultNotification,
            // bool ToRootOnly = false)` (IMessageTransferModule.cs 49) and the
            // compiler fills an optional parameter in at the call site, so 410's
            // two-argument call arrives here with the default beside them. The
            // flag is recorded and not asserted, because what the pin passes is
            // the pin's answer: 410 asks for the whole grid and not for the root
            // region alone, and a port that asked for the root alone would be
            // recorded as a different forward rather than refused here.
            if (args.Length != 3 || args[0] is not GridInstantMessage line || args[2] is not bool rootOnly)
                throw new InvalidOperationException(
                    $"unexpected IMessageTransferModule.SendInstantMessage shape: {args.Length} argument(s)");
            Forwards.Add(GridForward(line, LineTimestamp, rootOnly));
            return null;
        });
    }

    /// <summary>
    /// One seated agent's client. GetActiveClient (774-809) hands the presence's
    /// ControllingClient to ProcessMessageFromGroupSession, whose SessionSend
    /// branch calls SendInstantMessage on it at 584 — the one delivery a local
    /// fan-out makes — so the rig records that call and answers nothing else.
    /// Every GridInstantMessage is snapshotted at the call, because the pin
    /// overwrites toAgentID at 386 on each turn of the loop and hands every
    /// recipient the same object.
    /// </summary>
    sealed class DeliveryRig
    {
        readonly List<JsonObject> delivered;

        public DeliveryRig(UUID agent, FixtureScene scene, List<JsonObject> delivered)
        {
            Agent = agent;
            Scene = scene;
            this.delivered = delivered;
            Client = InputProxy.For<IClientAPI>((method, args) =>
            {
                switch (method)
                {
                    case "get_Scene":
                        return Scene;
                    case "get_AgentId":
                        return Agent;
                    case "SendInstantMessage":
                        if (args.Length != 1 || args[0] is not GridInstantMessage line)
                            throw new InvalidOperationException(
                                $"IClientAPI.SendInstantMessage arrived with {args.Length} argument(s)");
                        delivered.Add(Delivery(line));
                        return null;
                    default:
                        throw new InvalidOperationException($"unexpected IClientAPI.{method}");
                }
            });
        }

        public UUID Agent { get; }
        public FixtureScene Scene { get; }
        public IClientAPI Client { get; }
    }

    /// <summary>
    /// Seat one agent in the fixture scene, the way a login would: a
    /// ScenePresence whose IsChildAgent is false (1001) and whose
    /// ControllingClient is the recording client (769), in the map
    /// Scene.GetScenePresence (5725-5728) reads. Both are public settable
    /// properties and GetActiveClient reads nothing else off the presence, so
    /// the object is allocated without running ScenePresence's constructor
    /// (1180-1210) — which would need a local id, a LegacySitOffsets table, an
    /// AvatarAppearance and a user account service the bare FixtureScene does
    /// not have, and which no member of the path between GetActiveClient and the
    /// delivery at 584 touches. The map is reached by reflection because its
    /// only writer, SceneGraph.CreateAndAddChildScenePresence (716-753), is
    /// protected internal and would need a physics scene behind it.
    /// </summary>
    static void Seat(FixtureScene scene, UUID agent, IClientAPI client)
    {
        ScenePresence presence = (ScenePresence)RuntimeHelpers.GetUninitializedObject(typeof(ScenePresence));
        presence.IsChildAgent = false;
        presence.ControllingClient = client;
        Dictionary<UUID, ScenePresence> map =
            (Dictionary<UUID, ScenePresence>)PresenceMapField.GetValue(scene.SceneGraph);
        map[agent] = presence;
    }
}
