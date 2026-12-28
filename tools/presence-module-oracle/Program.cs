// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Q862 (P5.109): the presence half of the viewer's GenericMessage (261) door,
// recorded from the pinned PresenceModule running on the pin's own client
// stack. Every observation here runs the pin's own code: the packet enters
// through LLClientView.ProcessInPacket (12990), which is public, dispatches
// through ProcessPacketMethod (777-810) onto the client's own JobEngine, runs
// HandleGenericMessage (8983-9014), which calls the handler PresenceModule.OnNewClient
// registered (113), which is PresenceModule.OnRequestOnlineNotification
// (116-146), which asks the presence service and answers with SendAgentOnline
// (3446-3462) and SendAgentOffline (3464-3478).
//
// The world is the xfer-oracle pattern: SceneHelpers' scene, a TestLLUDPServer
// that is never started, a real LLUDPClient and a real LLClientView. The
// difference is where the answer is read from. SendAgentOnline and
// SendAgentOffline go through OutPacket (12895-12971) to
// LLUDPServer.SendPacket, which TestLLUDPServer overrides (62-67) to record the
// packet and its throttle category and not to call the base — so no datagram is
// ever split and none is ever enqueued, and the xfer oracle's outbox drain
// would see nothing. Each case therefore records TestLLUDPServer.PacketsSent
// and serialises it with the pin's own Packet.ToBytes, the same call
// SendPacket's else branch (705) makes.
//
// Three consequences are recorded rather than hidden. The MTU split
// (LLUDPServer.SendPacket 687-709, MTU 1400 at 238) is inside the override and
// so is not observable here: a notification past 1400 bytes leaves the pin as
// one recorded packet and would leave the running server as several datagrams.
// And the recorded datagram carries no sequence number or appended acks, which
// SendPacketData (763-835) and the outgoing-packet queue write after this
// point.
//
// The recorded bytes are the datagram, and not what Packet.ToBytes alone
// returns. ToBytes sets the zerocoded flag and leaves the body alone; the send
// path then zero-encodes it and keeps the coded form only while that is no
// longer than the raw one, clearing the flag when it is longer
// (SendPacketData 767-784). Wire below does those two steps with the pin's own
// ZeroEncode (711-750), in both directions: an outgoing notification takes the
// server's rule, and the request takes the viewer's, which keeps the coded form
// whenever it fits its buffer (OpenMetaverse Simulator.SendPacketData). A
// recording of ToBytes alone is a datagram no decoder can read, because the
// flag says the body is coded and the body is not.
//
// The presence service is a stub of the pin's own IPresenceService interface
// (six members, IPresenceService.cs 59-105), reached through the module's own
// protected field rather than through the scene: SceneHelpers registers a
// LocalPresenceServicesConnector as the scene's IPresenceService
// (SceneHelpers.cs 74, 91, 311-325) and SceneBase.RegisterModuleInterface
// appends without replacing (SceneBase.cs 407-419), while
// RequestModuleInterface<T> answers the first entry (493-499), so a stub
// registered on the scene would sit behind the connector and never be asked.
// Setting PresenceModule.m_PresenceService (51) before PresenceService (53-65)
// first reads it is the estate-delta oracle's workaround for the same shape
// (tools/estate-delta-oracle/Program.cs 413-446).
//
// The job engine is the client's own and is started, because QueueJob returns
// without queueing when the engine is not running (JobEngine.cs 184-185) and
// ProcessPacketMethod discards that return value (786). Each case queues a
// sentinel job after the packet: one worker, a FIFO queue, so the sentinel
// firing proves the packet's job ran and was not dropped.
//
// generate writes fixtures/presence-module/observations.json; verify recomputes
// and compares.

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
using OpenSim.Region.CoreModules.Avatar.InstantMessage;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Services.Interfaces;
using OpenSim.Tests.Common;

public static class Program
{
    static readonly UUID Agent = UUID.Parse("00000000-0000-4000-8000-000000000862");
    static readonly UUID Session = UUID.Parse("00000000-0000-4000-8000-000000000863");
    static readonly UUID Region = UUID.Parse("00000000-0000-4000-8000-000000000864");
    static readonly IPEndPoint Remote = new IPEndPoint(IPAddress.Loopback, 999);

    /// One agent id per row, from 0x8700 upward, so a recorded list reads as a
    /// list of names and no case collides with another's ids. The four the cases
    /// name are the first four of them.
    static UUID Id(int index) => UUID.Parse($"00000000-0000-4000-8000-{(0x8700 + index):x12}");

    static readonly UUID A = Id(0);
    static readonly UUID B = Id(1);
    static readonly UUID C = Id(2);
    static readonly UUID Z = Id(3);
    static readonly UUID E = Id(4);

    public static int Main(string[] args)
    {
        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine("usage: PresenceModuleOracle generate|verify <directory> --revision <40 hex>");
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
            Console.WriteLine("presence-module oracle: " + args[0] + " passed");
            return 0;
        }
        catch (Exception error)
        {
            Console.SetOut(report);
            File.WriteAllText(Path.Combine(AppContext.BaseDirectory, "oracle-error.log"), error.ToString());
            Console.Error.WriteLine(
                "presence-module oracle failed: " + error.GetType().Name + "; details in scratch oracle-error.log");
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
        string version = typeof(Utils).Assembly.GetName().Version?.ToString() ?? "?";
        if (version != "1.2.0.0")
            throw new InvalidOperationException(
                $"openmetaverse {version}; the recording pins 1.2.0.0 (UtopiaSkye.OpenMetaverse 1.2.9)");

        var document = new JsonObject
        {
            ["tool"] = "tools/presence-module-oracle",
            ["sources"] = new JsonArray(
                "Source/OpenSim.Region.CoreModules/Avatar/InstantMessage/PresenceModule.cs",
                "Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs",
                "Source/OpenSim.Region.ClientStack.LindenUDP/LLUDPClient.cs",
                "Source/OpenSim.Region.ClientStack.LindenUDP/LLUDPServer.cs",
                "Source/OpenSim.Services.Interfaces/IPresenceService.cs",
                "Source/OpenSim.Services.Connectors/Presence/PresenceServicesConnector.cs",
                "Source/OpenSim.Server.Base/ServerUtils.cs",
                "Source/OpenSim.Region.Framework/Scenes/SceneBase.cs",
                "Source/OpenSim.Framework.Monitoring/JobEngine.cs",
                "Source/OpenSim.Framework/Util.cs",
                "Tests/OpenSim.Tests.Common/Mock/TestLLUDPServer.cs",
                "Tests/OpenSim.Tests.Common/Helpers/ClientStackHelpers.cs",
                "Tests/OpenSim.Tests.Common/Helpers/SceneHelpers.cs"),
            ["env"] = new JsonObject
            {
                ["openmetaverse"] = version,
                // The ids every case draws on, and the two the client is built
                // with. A row records ids by name; this is the only place a name
                // becomes a number.
                ["agent"] = Agent.ToString(),
                ["session"] = Session.ToString(),
                ["region"] = Region.ToString(),
                ["ids"] = Ids(),
                // What PresenceModule.OnNewClient (113) registers, read back off
                // the live handler table rather than written here: the table's
                // keys are AddGenericPacketHandler's own normalisation
                // (LLClientView.cs 765-770).
                ["registered"] = null,
                // The method name the door answers, and the name it does not.
                ["method"] = "requestonlinenotification",
                // The terminator convention, measured on the two assemblies and
                // not asserted here. `Utils.StringToBytes` is what the pin's own
                // senders write a text field with (`LLClientView.cs` 4500, 6521)
                // and `Util.FieldToString` (`Util.cs` 1707) decodes a printable
                // field as its bytes minus the last one, so a field without a
                // terminator loses its final character and the dictionary lookup
                // at 8992 misses. Both readings are recorded: the Rust side's
                // port of `field_to_string` is checked against the pair and not
                // against a comment about it.
                ["terminator"] = new JsonObject
                {
                    ["written"] = Convert.ToHexString(Utils.StringToBytes(Method)),
                    ["read-back"] = Util.FieldToString(Utils.StringToBytes(Method)),
                    ["unterminated"] = Convert.ToHexString(Encoding.UTF8.GetBytes(Method)),
                    ["read-back-unterminated"] = Util.FieldToString(Encoding.UTF8.GetBytes(Method)),
                },
            },
            ["cases"] = new JsonArray(),
        };
        var cases = (JsonArray)document["cases"];

        // The handler table, from the world the first case builds: one world is
        // enough and it is the pin's own dictionary, so the recorded keys are
        // the normalised registration and not a copy of the literal.
        using (var probe = World.Open(true))
        {
            document["env"]["registered"] = new JsonArray(probe.HandlerNames().Select(name => (JsonNode)name).ToArray());
        }

        foreach (Func<JsonObject> build in new Func<JsonObject>[]
        {
            TwoOfThree,
            AllOnline,
            NoneOnline,
            NoParameters,
            NoParametersServiceEcho,
            DuplicateParameter,
            DuplicateParameterUnanswered,
            ServiceEchoUnrequested,
            ServiceOrderDiffers,
            DuplicateEcho,
            ServiceAnswersNull,
            ServiceThrows,
            EchoUserIdUnparseable,
            MethodMixedCaseAndPadded,
            MethodLowercase,
            MethodUnknown,
            NoModule,
            LongList,
            UuidLadder,
            UuidConstructor,
        })
        {
            cases.Add(build());
        }
        return document;
    }

    /// The id names the rows use, in the order the cases draw them.
    static JsonArray Ids()
    {
        var ids = new JsonArray();
        foreach ((string name, UUID id) in new (string, UUID)[]
                 {
                     ("a", A), ("b", B), ("c", C), ("z", Z), ("e", E),
                 })
        {
            ids.Add(new JsonObject { ["name"] = name, ["id"] = id.ToString() });
        }
        return ids;
    }

    #region The cases

    /// The shape a viewer's friend-list refresh asks for: three ids, the service
    /// reports two of them. The (322) carries the two the service echoed, in the
    /// service's order, and the (323) carries the one it did not.
    static JsonObject TwoOfThree() => Case("two-of-three", true, world =>
    {
        world.Service.Answer = new[] { Row(B), Row(C) };
        world.Request(Method, A.ToString(), B.ToString(), C.ToString());
    });

    /// Every requested id answered: `offline` stays empty and the second guard
    /// (144) holds the (323) back. A viewer sees one packet, not two.
    static JsonObject AllOnline() => Case("all-online", true, world =>
    {
        world.Service.Answer = new[] { Row(A), Row(B) };
        world.Request(Method, A.ToString(), B.ToString());
    });

    /// Nothing answered: `online` stays empty and the (323) names every
    /// requested id, in request order. This is also what the pin answers when
    /// the service reports nobody present at all.
    static JsonObject NoneOnline() => Case("none-online", true, world =>
    {
        world.Request(Method, A.ToString(), B.ToString());
    });

    /// An empty parameter list. The handler still asks the service (124), whose
    /// query string carries no `uuid[]=` term, and with nothing answered both
    /// lists stay empty and both guards hold. No packet goes out.
    static JsonObject NoParameters() => Case("no-parameters", true, world =>
    {
        world.Request(Method);
    });

    /// An empty parameter list and an id the service echoes anyway: `online` is
    /// the service's echo and is not filtered by what was asked for, so a (322)
    /// goes out naming an id nobody requested.
    static JsonObject NoParametersServiceEcho() => Case("no-parameters-service-echo", true, world =>
    {
        world.Service.Answer = new[] { Row(A) };
        world.Request(Method);
    });

    /// The same id twice in the parameter list. The offline walk (135-140) tests
    /// `!offline.Contains(uuid)` as well as `!online.Contains(uuid)`, so the
    /// second copy is dropped and the (323) would name the id once — but the
    /// service answers it, so it lands in `online` and no (323) goes out.
    static JsonObject DuplicateParameter() => Case("duplicate-parameter", true, world =>
    {
        world.Service.Answer = new[] { Row(A) };
        world.Request(Method, A.ToString(), A.ToString());
    });

    /// The same id twice, unanswered: the offline walk's own de-duplication, and
    /// a (323) naming the id once.
    static JsonObject DuplicateParameterUnanswered() => Case("duplicate-parameter-unanswered", true, world =>
    {
        world.Request(Method, A.ToString(), A.ToString(), B.ToString());
    });

    /// The service answers an id that was not requested, ahead of one that was:
    /// `online` is in the service's order and holds both.
    static JsonObject ServiceEchoUnrequested() => Case("service-echo-unrequested", true, world =>
    {
        world.Service.Answer = new[] { Row(Z), Row(A) };
        world.Request(Method, A.ToString());
    });

    /// The service answers in a different order from the request: `online`
    /// follows the service (129-134) and `offline` follows the request (135-140),
    /// so the two lists are in two different orders in one answer.
    static JsonObject ServiceOrderDiffers() => Case("service-order-differs", true, world =>
    {
        world.Service.Answer = new[] { Row(C), Row(A) };
        world.Request(Method, A.ToString(), B.ToString(), C.ToString());
    });

    /// The service answers the same id twice: `online`'s `Contains` walk
    /// (132-133) keeps the first and drops the second.
    static JsonObject DuplicateEcho() => Case("duplicate-echo", true, world =>
    {
        world.Service.Answer = new[] { Row(A), Row(A), Row(B) };
        world.Request(Method, A.ToString(), B.ToString());
    });

    /// `GetAgents` answers null. The pin's connector does this on an empty reply
    /// body (PresenceServicesConnector.cs 322-326) and the handler's `foreach`
    /// (129) throws on it; HandleGenericMessage's catch (9008-9012) swallows the
    /// throw and nothing goes out. A (323) naming every id is a different answer
    /// and is not what the pin sends here.
    static JsonObject ServiceAnswersNull() => Case("service-answers-null", true, world =>
    {
        world.Service.Answer = null;
        world.Request(Method, A.ToString(), B.ToString());
    });

    /// The service throws, which is what a connector whose request failed does
    /// when it does not catch. Same swallow, same nothing.
    static JsonObject ServiceThrows() => Case("service-throws", true, world =>
    {
        world.Service.Throw = true;
        world.Request(Method, A.ToString());
    });

    /// The service answers a row whose `UserID` is not a uuid. `new UUID(pi.UserID)`
    /// (131) throws, the catch swallows it and nothing goes out — not a partial
    /// answer, which a viewer could mistake for a complete one.
    static JsonObject EchoUserIdUnparseable() => Case("echo-user-id-unparseable", true, world =>
    {
        world.Service.Answer = new[] { new PresenceInfo { UserID = "not-a-uuid", RegionID = Region } };
        world.Request(Method, A.ToString());
    });

    /// The name the packet carries is mixed case and padded. `HandleGenericMessage`
    /// lower-cases and trims it (8990) before the dictionary lookup, which is the
    /// same normalisation `AddGenericPacketHandler` (767) applied at
    /// registration, so this reaches the handler and answers as `two-of-three`
    /// does.
    static JsonObject MethodMixedCaseAndPadded() => Case("method-mixed-case-and-padded", true, world =>
    {
        world.Service.Answer = new[] { Row(B), Row(C) };
        world.Request("  RequestOnlineNotification ", A.ToString(), B.ToString(), C.ToString());
    });

    /// The method registered with different capitalisation from the one the
    /// packet carries, so the two normalisations meet: registration trims and
    /// lower-cases "RequestOnlineNotification" (113 through 767), the packet
    /// carries the same words in lower case.
    static JsonObject MethodLowercase() => Case("method-lowercase", true, world =>
    {
        world.Service.Answer = new[] { Row(A) };
        world.Request("requestonlinenotification", A.ToString());
    });

    /// A method no module registered: the dictionary misses (8992), nothing is
    /// built and the service is never asked. The recorded call list is the
    /// evidence, not the absent packets.
    static JsonObject MethodUnknown() => Case("method-unknown", true, world =>
    {
        world.Request("requestoffline", A.ToString());
    });

    /// No PresenceModule on the client at all, which is the shape a region whose
    /// module configuration does not name it has: `HandleGenericMessage` returns
    /// at 8985-8986 before reading the packet, and the service is never asked.
    static JsonObject NoModule() => Case("no-module", false, world =>
    {
        world.Request(Method, A.ToString());
    });

    /// A list long enough that the packet is past the pin's MTU. The recording
    /// carries it as the one packet the pin built; the split at
    /// LLUDPServer.SendPacket 687-709 is inside the override TestLLUDPServer
    /// installs and so is not observable here. docs/found/Q862.md records the
    /// difference and the bound that keeps it out of reach.
    static JsonObject LongList() => Case("long-list", true, world =>
    {
        int count = 86;
        var asked = new string[count];
        var answered = new PresenceInfo[count];
        for (int index = 0; index < count; index++)
        {
            asked[index] = Id(index).ToString();
            answered[index] = Row(Id(index));
        }
        world.Service.Answer = answered;
        world.Request(Method, asked);
    });

    /// The parameter spellings `OpenMetaverse.UUID` accepts and refuses, which
    /// no source reading settles: the class lives in the UtopiaSkye.OpenMetaverse
    /// package, not in the pin. Each row asks for one spelling and records
    /// whether the handler threw at 137 (nothing goes out) or parsed (the (323)
    /// carries the parsed id, which is the spelling's normal form).
    static JsonObject UuidLadder()
    {
        // Every text row carries its terminator, so each row measures the
        // spelling and not the truncation `FieldToString` applies to a field
        // written without one. The last two rows carry none and measure the two
        // branches of `FieldToString` instead: an empty field returns at 1683
        // before the last byte is dropped, and a field holding a byte outside
        // printable ASCII takes the hex dump at 1711-1736, which drops nothing.
        (string Name, byte[] Parameter)[] ladder =
        {
            ("dashed", Field("00000000-0000-4000-8000-000000000861")),
            ("nodash", Field("00000000000040008000000000000861")),
            ("uppercase", Field("00000000-0000-4000-8000-00000000086A")),
            ("braces", Field("{00000000-0000-4000-8000-000000000861}")),
            ("urn", Field("urn:uuid:00000000-0000-4000-8000-000000000861")),
            ("padded", Field("  00000000-0000-4000-8000-000000000861  ")),
            ("short", Field("00000000-0000-4000-8000-000000000086")),
            ("long", Field("00000000-0000-4000-8000-00000000008611")),
            ("hex31", Field("0000000000004000800000000000086")),
            ("dash-extra", Field("0000-0000-0000-4000-8000-000000000861")),
            ("tab-padded", Field("\t00000000-0000-4000-8000-000000000861\t")),
            ("nonhex", Field("zzzzzzzz-zzzz-4000-8000-000000000861")),
            ("empty-field", Utf8("")),
            // A raw sixteen-byte uuid, which is what a viewer that writes the
            // field as the wire formats it does. `Util.FieldToString`
            // (`Util.cs` 1680-1740) hex-dumps a field with any byte outside
            // printable ASCII, so the handler is handed a hex dump and not a
            // uuid, and 137 throws on it.
            ("raw16", Raw16(E)),
        };

        var document = new JsonObject { ["case"] = "uuid-ladder", ["rows"] = new JsonArray() };
        var rows = (JsonArray)document["rows"];
        foreach ((string name, byte[] parameter) in ladder)
        {
            using var world = World.Open(true);
            world.Clear();
            world.RequestBytes(Method, parameter);
            JsonObject row = new()
            {
                ["row"] = name,
                ["in"] = world.LastInput,
                ["calls"] = world.Calls(),
                ["answer"] = world.Answered(),
            };
            (JsonArray online, JsonArray offline) = world.NoticeIds();
            row["online"] = online;
            row["offline"] = offline;
            row["sent"] = world.Sent();
            rows.Add(row);
        }
        return document;
    }

    /// The accept set of `OpenMetaverse.UUID`'s string constructor, measured on
    /// the assembly the pin links and not inferred from the handler's rows above.
    /// Both `PresenceModule.OnRequestOnlineNotification` walks build a uuid from
    /// text — `new UUID(pi.UserID)` (131) from the service's answer and
    /// `new UUID(s)` (137) from the parameter the viewer sent — so the rule the
    /// port has to hold is this constructor's, and the constructor lives in
    /// `UtopiaSkye.OpenMetaverse` rather than in the pin. Each text goes to the
    /// constructor on its own and is recorded as the sixteen bytes it produced or
    /// the word `throws`; the handler's own rows then check the two agree.
    ///
    /// The texts are chosen to cut the rule apart rather than to cover it: the
    /// dashed and bare-hex forms a viewer really sends, the lengths either side
    /// of both, padding at either end and with a tab, a fifth dash, braces, a
    /// urn, trailing words, and one invalid hex digit. The block at the end adds
    /// the trim set — CR, LF, both C# vertical tabs, U+00A0 and a sign — a
    /// thirty-five character dashed form, a padded bare form on either side of
    /// the thirty-digit mark, and one non-BMP character, which is one Rust
    /// `char` and two UTF-16 code units.
    static JsonObject UuidConstructor()
    {
        string[] texts =
        {
            "00000000-0000-4000-8000-000000000861",
            "00000000000040008000000000000861",
            "000000000000400080000000000008611",
            "0000000000004000800000000000086",
            "000000000000400080000000000008610000",
            "  00000000-0000-4000-8000-000000000861  ",
            " 00000000-0000-4000-8000-000000000861",
            "00000000-0000-4000-8000-000000000861 ",
            "\t00000000-0000-4000-8000-000000000861",
            "00000000-0000-4000-8000-0000000008611",
            "00000000-0000-4000-8000-000000000086",
            "00000000-0000-4000-8000-0000000000861",
            "0000-0000-0000-4000-8000-000000000861",
            "{00000000-0000-4000-8000-000000000861}",
            "urn:uuid:00000000-0000-4000-8000-000000000861",
            "00000000-0000-4000-8000-00000000086Z",
            "00000000-0000-4000-8000-000000000861 extra",
            "",
            // The trim set, which is the one part of the rule a reader could
            // guess wrong: `Trim()` takes every whitespace character, `Trim(' ')`
            // takes spaces alone, and the tab row above already separates the
            // two. These separate the rest — CR, LF, the two C# vertical tabs,
            // U+00A0 which `Char.IsWhiteSpace` calls white and `Trim()` takes,
            // and a sign, which no trim takes.
            "\r00000000-0000-4000-8000-000000000861",
            "00000000-0000-4000-8000-000000000861\r",
            "\n00000000-0000-4000-8000-000000000861",
            "\u000B00000000-0000-4000-8000-000000000861",
            "\u000C00000000-0000-4000-8000-000000000861",
            "\u00A0" + "00000000-0000-4000-8000-000000000861",
            "00000000-0000-4000-8000-000000000861" + "\u00A0",
            "+00000000-0000-4000-8000-000000000861",
            // The trim happens before either length test: a bare-hex form of
            // exactly thirty-two digits still fits after a space lands on either
            // side of it, and the thirty-first-digit row above is what refuses.
            "00000000000040008000000000000861 ",
            " 00000000000040008000000000000861",
            // Thirty-five characters with the four dashes in the dashed places.
            // The dashed reading needs thirty-six, so this falls to the bare one,
            // whose first thirty-two carry the dashes and refuse: the row tells
            // the length test apart from "the dashes are in the right places".
            "00000000-0000-4000-8000-00000000086",
            // One non-BMP character in front, which is one Rust `char` and two
            // UTF-16 code units. Both readings refuse it, and the pair is here so
            // the port can say why indexing `char` is the same answer here.
            "\U0001F600" + "00000000-0000-4000-8000-000000000861",
        };

        var document = new JsonObject { ["case"] = "uuid-ctor", ["rows"] = new JsonArray() };
        var rows = (JsonArray)document["rows"];
        foreach (string text in texts)
        {
            JsonNode bytes;
            try
            {
                bytes = JsonValue.Create(Convert.ToHexString(new UUID(text).GetBytes()));
            }
            catch (Exception)
            {
                bytes = JsonValue.Create("throws");
            }
            rows.Add(new JsonObject { ["text"] = text, ["bytes"] = bytes });
        }
        return document;
    }

    static string Method => "requestonlinenotification";

    static byte[] Utf8(string text) => Encoding.UTF8.GetBytes(text);

    /// One variable-length text field as a viewer writes it: the text and its
    /// NUL terminator. The terminator is not decoration. `Util.FieldToString`
    /// (`Util.cs` 1707) decodes a printable field as `bytes[0 .. Length - 1]`,
    /// so a field written without one arrives one character short —
    /// `"requestonlinenotification"` becomes `"requestonlinenotificatio"`,
    /// misses the dictionary at 8992 and the case records nothing at all.
    /// `env.terminator` carries both readings, measured on the assemblies.
    static byte[] Field(string text)
    {
        byte[] bytes = Encoding.UTF8.GetBytes(text);
        byte[] field = new byte[bytes.Length + 1];
        Buffer.BlockCopy(bytes, 0, field, 0, bytes.Length);
        return field;
    }

    /// The sixteen raw bytes of a uuid, which is what a viewer's packet field
    /// holds for a field the wire formats as one. `UUID.GetBytes()` is the
    /// assembly's own accessor, the one `LLClientView.SendEstateList` writes
    /// agent ids with (`LLClientView.cs` 6555-6560 at Pin10).
    static byte[] Raw16(UUID id)
    {
        byte[] bytes = id.GetBytes();
        if (bytes.Length != 16)
            throw new InvalidOperationException($"a uuid is {bytes.Length} bytes, not 16");
        return bytes;
    }

    /// One answered row: the presence service's own shape, whose `UserID` is the
    /// text the handler parses back into a uuid at 131.
    static PresenceInfo Row(UUID id) => new() { UserID = id.ToString(), RegionID = Region };

    /// The `AgentData` a viewer's generic message carries: the session's own
    /// agent and session ids, and no transaction, which is what the pin's own
    /// outbound generic message writes at 4497 and what
    /// `HandleGenericMessage` (8983-9014) never reads.
    ///
    /// It is not decoration for the replay. A circuit checks a packet's agent
    /// and session ids against the login it is serving and drops the datagram
    /// when they are not the session's, so a recording whose `AgentData` is nil
    /// is a packet that server refuses before the door is ever reached — and
    /// this row would then witness nothing about the door.
    static GenericMessagePacket.AgentDataBlock ViewerAgentData() => new()
    {
        AgentID = Agent,
        SessionID = Session,
        TransactionID = UUID.Zero,
    };

    /// The datagram the pin's send path would put on the wire for `packet`, and
    /// the only form of the recording a decoder can read.
    ///
    /// `Packet.ToBytes()` sets the zerocoded flag and leaves the body alone, so
    /// what it returns is not a datagram yet. `SendPacketData` (763-835) reads
    /// that flag — `Helpers.MSG_ZEROCODED` at 767, the `0x80` bit
    /// `ferroan-protocol`'s decoder names the same bit — calls the pin's own
    /// `LLUDPServer.ZeroEncode` (711-750), keeps the coded form only while
    /// `testlen <= dataLength` (777-782) and clears the flag when the coded form
    /// came out longer (783-784). The two branches below are those two steps,
    /// and a packet the template leaves unencoded takes the first, since its
    /// bytes carry no flag.
    ///
    /// `dest` is twice the source because `ZeroEncode` writes a two-byte escape
    /// for each isolated zero and never shrinks anything: its worst case is
    /// `6 + 2 * (n - 6)`, which is under `2n`. The flag is cleared on a copy and
    /// not on what `ToBytes` returned, which may be a pooled buffer.
    static string Wire(Packet packet)
    {
        byte[] raw = packet.ToBytes();
        byte[] data = new byte[raw.Length];
        Buffer.BlockCopy(raw, 0, data, 0, raw.Length);
        if ((data[0] & 0x80) == 0)
            return Convert.ToHexString(data);
        byte[] coded = new byte[data.Length * 2];
        int testlen = LLUDPServer.ZeroEncode(data, data.Length, coded);
        if (testlen <= data.Length)
            return Convert.ToHexString(coded, 0, testlen);
        data[0] = (byte)(data[0] & ~0x80);
        return Convert.ToHexString(data);
    }

    /// One case: a world of its own, the arrangement, and what went out.
    static JsonObject Case(string name, bool withModule, Action<World> arrange)
    {
        using var world = World.Open(withModule);
        world.Clear();
        arrange(world);
        JsonObject document = new()
        {
            ["case"] = name,
            ["module"] = withModule,
            ["in"] = world.LastInput,
            ["calls"] = world.Calls(),
            ["answer"] = world.Answered(),
        };
        (JsonArray online, JsonArray offline) = world.NoticeIds();
        document["online"] = online;
        document["offline"] = offline;
        document["sent"] = world.Sent();
        return document;
    }

    #endregion

    #region The world

    /// One region's presence door on the pin's own client stack: the xfer
    /// oracle's wiring, a PresenceModule subscribed to that viewer through the
    /// scene's own event, and a stub presence service the module holds. One
    /// world per case, so no case inherits another's registrations, packets or
    /// service answers.
    sealed class World : IDisposable
    {
        public readonly TestLLUDPServer Udp;
        public readonly LLUDPClient Client;
        public readonly LLClientView View;
        public readonly StubPresence Service;
        public readonly PresenceModule Module;

        /// The datagram the last request went out as, written by `Wire` from the
        /// packet the pin built. The fixture's input is these bytes and not the
        /// strings the case passed: a replay that built its own input from the
        /// strings would prove only that Ferroan's encoder and decoder agree with
        /// each other, and one that fed it `ToBytes` would hand a decoder a
        /// datagram whose flag and body disagree.
        public string LastInput = "";

        static readonly FieldInfo handlers = typeof(LLClientView).GetField(
            "m_genericPacketHandlers", BindingFlags.NonPublic | BindingFlags.Instance)
            ?? throw new InvalidOperationException("LLClientView.m_genericPacketHandlers is gone");

        public static World Open(bool withModule)
        {
            Scene scene = new SceneHelpers().SetupScene("PresenceModuleOracle", Region, 1000, 1000);
            TestLLUDPServer udp = ClientStackHelpers.AddUdpServer(scene);
            var client = new LLUDPClient(udp, udp.ThrottleRates, udp.Throttle, 1, Agent, Remote, 0, 0);
            var session = new AuthenticateResponse { Authorised = true, LoginInfo = new Login() };
            var view = new LLClientView(scene, udp, client, session, Agent, Session, 1);
            var service = new StubPresence();
            // The engine the packet's job is queued on. Start() only sets the
            // flag and the cancellation source (JobEngine.cs 83-94); the worker
            // comes from QueueJob's own spawn (193-197). Without it QueueJob
            // returns false and drops the job (184-185), which ProcessPacketMethod
            // discards (786) and the case would record as an empty answer.
            view.m_asyncPacketProcess.Start();
            PresenceModule module = null;
            if (withModule)
            {
                module = new SeededPresenceModule(service);
                module.Initialise(null);
                // The pin's own wiring (71-78): the scene is added, OnNewClient is
                // subscribed and the module registers itself as the region's
                // IPresenceModule. The subscription is what reaches the handler.
                module.AddRegion(scene);
                scene.EventManager.TriggerOnNewClient(view);
            }
            return new World(udp, client, view, service, module);
        }

        World(TestLLUDPServer udp, LLUDPClient client, LLClientView view, StubPresence service,
            PresenceModule module)
        {
            Udp = udp;
            Client = client;
            View = view;
            Service = service;
            Module = module;
        }

        public void Dispose()
        {
            try
            {
                View.m_asyncPacketProcess.Stop();
                // The recorded packets are already taken; closing stops whatever
                // the client view started, as the xfer oracle's World does.
                View.Close(false, true);
            }
            catch (Exception)
            {
            }
        }

        /// The keys of the client's handler table, which is
        /// AddGenericPacketHandler's normalisation of what the module registered
        /// (765-770) and nothing else.
        public string[] HandlerNames()
        {
            if (handlers.GetValue(View) is not IDictionary table)
                throw new InvalidOperationException("the handler table is not a dictionary");
            var names = new string[table.Count];
            int index = 0;
            foreach (object key in table.Keys)
                names[index++] = (string)key;
            Array.Sort(names, StringComparer.Ordinal);
            return names;
        }

        /// The requests the packets recorded so far would have been counted
        /// against, and the packets themselves. Called before each arrangement so
        /// a case records only its own.
        public void Clear()
        {
            Udp.PacketsSent.Clear();
            Udp.CategoriesSent.Clear();
            Service.Reset();
            LastInput = "";
        }

        /// One viewer request, through ProcessInPacket (12990) and the client's
        /// own job engine, then the sentinel that proves the job ran.
        public void Request(string method, params object[] parameters)
        {
            var blocks = new List<GenericMessagePacket.ParamListBlock>();
            foreach (object parameter in parameters)
                blocks.Add(new GenericMessagePacket.ParamListBlock { Parameter = Bytes(parameter) });
            var packet = new GenericMessagePacket
            {
                AgentData = ViewerAgentData(),
                MethodData = new GenericMessagePacket.MethodDataBlock
                {
                    Method = Field(method),
                },
                ParamList = blocks.ToArray(),
            };
            Send(packet);
        }

        /// The same, with the parameters given as the raw field bytes a viewer
        /// writes rather than as text. The method still carries its terminator:
        /// `RequestBytes` exists for the parameter spellings the ladder probes
        /// and not for the method.
        public void RequestBytes(string method, params byte[][] parameters)
        {
            var blocks = new List<GenericMessagePacket.ParamListBlock>();
            foreach (byte[] parameter in parameters)
                blocks.Add(new GenericMessagePacket.ParamListBlock { Parameter = parameter });
            Send(new GenericMessagePacket
            {
                AgentData = ViewerAgentData(),
                MethodData = new GenericMessagePacket.MethodDataBlock { Method = Field(method) },
                ParamList = blocks.ToArray(),
            });
        }

        static byte[] Bytes(object parameter) => parameter switch
        {
            string text => Field(text),
            byte[] raw => raw,
            _ => throw new ArgumentException("a parameter is text or bytes"),
        };

        void Send(Packet packet)
        {
            LastInput = Wire(packet);
            View.ProcessInPacket(packet);
            Wait();
        }

        /// The job the packet was queued on, then a sentinel. One worker takes
        /// the queue in order (JobEngine.cs 218-261), so the sentinel firing
        /// proves the packet's job ran to completion — including the part whose
        /// exception HandleGenericMessage caught — and was not dropped.
        void Wait()
        {
            using var done = new ManualResetEventSlim(false);
            if (!View.m_asyncPacketProcess.QueueJob("presence-oracle-sentinel", () => done.Set()))
                throw new InvalidOperationException("the client's job engine refused the sentinel job");
            if (!done.Wait(TimeSpan.FromSeconds(30)))
                throw new TimeoutException("the sentinel job never ran");
        }

        /// The strings the presence service was asked for, one entry per call.
        /// This is the argument list of the single `getagents` the handler builds
        /// (124), read back as the `Util.FieldToString` results the packet
        /// carried (8999).
        public JsonArray Calls()
        {
            var calls = new JsonArray();
            foreach (string[] call in Service.Calls)
            {
                var call_ = new JsonArray();
                foreach (string argument in call)
                    call_.Add(argument);
                calls.Add(call_);
            }
            return calls;
        }

        /// The agent ids of the two notifications, read off the packets the
        /// client built rather than off their bytes: the (322)'s `AgentBlock`
        /// list (3448-3459) and the (323)'s (3467-3475). The region's replay of
        /// the two walks needs the lists the handler produced and not only the
        /// packets they became. They are arrays and not one object so a row can
        /// put them straight into its own document: a `JsonNode` has one parent.
        public (JsonArray Online, JsonArray Offline) NoticeIds()
        {
            var online = new JsonArray();
            var offline = new JsonArray();
            foreach (Packet packet in Udp.PacketsSent)
            {
                switch (packet)
                {
                    case OnlineNotificationPacket notification:
                        foreach (OnlineNotificationPacket.AgentBlockBlock block in notification.AgentBlock)
                            online.Add(block.AgentID.ToString());
                        break;
                    case OfflineNotificationPacket notification:
                        foreach (OfflineNotificationPacket.AgentBlockBlock block in notification.AgentBlock)
                            offline.Add(block.AgentID.ToString());
                        break;
                    default:
                        throw new InvalidOperationException(
                            $"the presence module sent a {packet.Type}, which this row does not write");
                }
            }
            return (online, offline);
        }

        /// What the stub answered, in the form the handler reads it: the `UserID`
        /// text of each row (131), `null` where `GetAgents` answered null, or the
        /// word `throws` where it threw. The region's replay of the two walks
        /// needs the answer and not only the packets it produced.
        public JsonNode Answered()
        {
            if (Service.Throw)
                return JsonValue.Create("throws");
            if (Service.Answer is null)
                return null;
            var rows = new JsonArray();
            foreach (PresenceInfo row in Service.Answer)
                rows.Add(row.UserID);
            return rows;
        }

        /// The packets the client sent, in order, each written as the datagram
        /// the send path would produce with the throttle category
        /// TestLLUDPServer recorded beside it. `length` is the packet's own
        /// `Length` property, which is the number `LLUDPServer.SendPacket`
        /// (691-702) adds 20 to and compares with `MTU` (238) to decide whether
        /// to split, so the recording carries the two numbers the split rests on
        /// and not only the bytes.
        ///
        /// `Wire` is `ToBytes` for both of these: neither the (322) nor the
        /// (323) is zerocoded in the message template, so neither carries the
        /// flag `SendPacketData` tests and the body goes out as it stands. It is
        /// called anyway so the two recordings are the same derivation, and so a
        /// template that ever codes them changes the fixture and not this code.
        public JsonArray Sent()
        {
            var sent = new JsonArray();
            for (int index = 0; index < Udp.PacketsSent.Count; index++)
            {
                Packet packet = Udp.PacketsSent[index];
                sent.Add(new JsonObject
                {
                    ["type"] = (int)packet.Type,
                    ["name"] = packet.Type.ToString(),
                    ["category"] = (int)Udp.CategoriesSent[index],
                    ["length"] = packet.Length,
                    ["mtu"] = LLUDPServer.MTU,
                    ["bytes"] = Wire(packet),
                });
            }
            return sent;
        }
    }

    /// The pin's module with its presence service already held, so
    /// `PresenceService` (53-65) never asks the scene. See the header comment.
    sealed class SeededPresenceModule : PresenceModule
    {
        public SeededPresenceModule(IPresenceService service) => m_PresenceService = service;
    }

    /// The six members of the pin's `IPresenceService` (IPresenceService.cs
    /// 59-105). Only `GetAgents` is reached by this row; the other five answer
    /// and record nothing, because the module never calls them.
    sealed class StubPresence : IPresenceService
    {
        public List<string[]> Calls { get; } = new();
        public PresenceInfo[] Answer { get; set; } = new PresenceInfo[0];
        public bool Throw { get; set; }

        public void Reset()
        {
            Calls.Clear();
            Answer = new PresenceInfo[0];
            Throw = false;
        }

        public bool LoginAgent(string userID, UUID sessionID, UUID secureSessionID) => true;

        public bool LogoutAgent(UUID sessionID) => true;

        public bool LogoutRegionAgents(UUID regionID) => true;

        public bool ReportAgent(UUID sessionID, UUID regionID) => true;

        public PresenceInfo GetAgent(UUID sessionID) => null;

        public PresenceInfo[] GetAgents(string[] userIDs)
        {
            Calls.Add(userIDs);
            if (Throw)
                throw new InvalidOperationException("the stub answers a failure");
            return Answer;
        }
    }

    #endregion
}