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
    static readonly UUID GroupX = UUID.Parse("75300002-0000-4000-8000-000000000001");
    static readonly UUID RegionId = UUID.Parse("75300003-0000-4000-8000-000000000001");

    // The name the rig's connector answers for every group, and the name the
    // recorded start reply carries as session_name.
    const string GroupName = "Chatter Group One";

    const string StartReplyEvent = "ChatterBoxSessionStartReply";
    const string AgentListEvent = "ChatterBoxSessionAgentListUpdates";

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
        + "TryGetQueue";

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

    // The grid-path handler that carries SessionAdd and SessionDrop; the
    // private start path above reads neither dialog.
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
        string path = Path.Combine(directory, Fixture);

        if (args[0] == "generate")
        {
            File.WriteAllText(path, text);
            Console.WriteLine($"group-chat: {gateCount} gate rows, {caseCount} case rows, {text.Length} bytes");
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
        Console.WriteLine($"group-chat: {gateCount} gate rows and {caseCount} case rows match at {args[3]}");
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
    /// The five case rows, one narrative over one module, one scene and one
    /// event queue instance, in the order listed: the queue is drained after
    /// each case and <c>tracked</c> is the state the case left. The first two
    /// rows drive the start path (OnInstantMessage, dialog 15); the middle
    /// two drive the grid path's tracking dialogs (ProcessMessageFromGroupSession,
    /// SessionAdd 13 and SessionDrop 18); the last drives the start path again
    /// after the drop, which is the only case where the drop is observable —
    /// AgentInvitedToGroupChatSession (851-865) removes the agent from the
    /// dropped list on every start.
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
    /// SessionAdd and SessionDrop branches never use it — only the
    /// SessionSend branch, which no row drives, reads it.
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

    static JsonObject Row(int index, string label, byte dialog, UUID fromAgent, UUID toAgent, UUID group,
        bool joinChat, GroupsMessagingModule module, Queue<byte[]> queue, List<string> calls)
    {
        var queued = new JsonArray();
        while (queue.Count > 0)
        {
            byte[] bytes = queue.Dequeue();
            queued.Add(new JsonObject
            {
                // The recipient the pin's Enqueue was called with: the
                // rig's client answers AgentId with AgentA on every case.
                ["to_agent"] = AgentA.ToString(),
                ["message"] = EventName(bytes),
                ["bytes_base64"] = Convert.ToBase64String(bytes),
            });
        }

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
    /// two names cannot contain one another, so a byte array naming both,
    /// or neither, is a rig fault and throws.
    /// </summary>
    static string EventName(byte[] bytes)
    {
        string text = Encoding.UTF8.GetString(bytes);
        string found = null;
        foreach (string name in new[] { StartReplyEvent, AgentListEvent })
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
    /// module actually asked for, in call order, and answers the start
    /// path's two reads — GetGroupRecord with the group, and
    /// GetAgentGroupMembership with or without the JoinChat power the case
    /// sets. Every other member throws by name: no row's path reaches one,
    /// and a pin move that made the start path ask for a third read would
    /// fail the run rather than answer a default.
    /// </summary>
    sealed class GroupDataRig
    {
        public readonly List<string> Calls = new();
        public bool JoinChat = true;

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
                case "GetAgentGroupMembership":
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
}
