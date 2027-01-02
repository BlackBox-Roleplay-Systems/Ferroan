// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Q972 (FIX 4): the two friendship doors that *end* a friendship or *move* its
// rights, recorded from the pinned FriendsModule running on the pin's own client
// stack with **both viewers real**.
//
// The finding this closes: the 58-byte TerminateFriendship and 63-byte
// GrantUserRights fixtures under fixtures/oracle/packet/ describe individual
// datagrams -- fixtures/oracle/manifest.json 10459 and 10839 -- and the behavior
// test that reads them starts the Rust service at
// crates/ferroan-region/tests/friendships.rs. Neither can say what the pin's own
// LLClientView sent. This records the two operations against a clean Pin10
// checkout (7dbaf74dd6d4c520d31875b7e37a31fade29323a), every packet each one
// writes in order, per client, with its bytes and its decoded fields beside the
// bytes, and every refusal each one can reach -- including the two that write a
// (134) alert and nothing else.
//
// A viewer's packet enters through LLClientView.ProcessInPacket (12990 at Pin10),
// dispatches through ProcessPacketMethod (777-810) onto the client's own
// JobEngine, and reaches HandlerTerminateFriendship (9175-9181) or
// HandleGrantUserRights (12427-12433), each of which raises the delegate
// FriendsModule.OnNewClient (352-373) subscribed. What follows is the module's
// own: RemoveFriendship (804-832) and GrantRights (891-946), the two protected
// virtual writes behind them (StoreRights 1133-1137, DeleteFriendship
// 1150-1155), and the two Local* helpers (1012-1026, 1028-1054) that decide
// whether the other viewer is here.
//
// The world is the friends-module oracle's with one change, and that change is
// the row.
//
// **The friend is a second real LLClientView, not the pin's TestClient.**
// `TestClient.SendChangeUserRights` (TestClient.cs 1480-1482) is an empty body
// and `TestClient` overrides neither `SendTerminateFriend` (4167-4174) nor
// `SendAlertMessage` (3186-3192), so a seated TestClient would have silently
// dropped the (321) that FriendsModule.cs 1044 writes and the (300) that 1018
// writes, and the second half of both doors would have recorded as nothing. The
// friend is therefore built exactly as the asker is: its own SequencedUdp, its
// own LLUDPClient, its own LLClientView, its own started JobEngine -- and it is
// seated through the public `SceneHelpers.AddScenePresence` (543-561), whose
// stage 2 is `scene.AddNewAgent(client, PresenceType.User)` (581) and whose
// stage 3 is `CompleteMovement`. Every oracle in tools/ before this one seats a
// presence with a TestClient, for the reason at trap 2 below.
//
// **One server and one sequenced log per client.** `TestLLUDPServer.SendPacket`
// (62-67) ignores its `udpClient` argument entirely, so per-client attribution
// cannot come from the packet boundary alone; it comes from two servers, one per
// viewer, each naming its owner. Both are `ClientStackHelpers.AddUdpServer`'s
// construction (80 and 83-92) line for line -- the same five arguments to the same
// constructor (TestLLUDPServer.cs 50-54) and the same `AddScene` -- and both add
// the *same* scene, which `LLUDPServer.AddScene` (519-534) allows because its
// guard is on the server's own `Scene` field and its `StatsManager.RegisterStat`
// (408-433) answers false for a stat name already registered without throwing.
// Each server's override runs the base first, so `PacketsSent` and
// `CategoriesSent` keep the entries their indices refer to, then hands the
// client, the packet and the category to the one ordered log both append to.
// The log row also carries `LLUDPClient.AgentID`, read off the client the pin
// passed, so a server and a client that disagreed would show.
//
// **Each server also carries a socket, injected into a private field.**
// `SendRegionHandshake` -- `CompleteMovement`'s call at ScenePresence.cs 2439, so
// part of every seating -- is the one send that does not route through
// `SendPacket`: it calls the three-argument `SendUDPPacket` (LLUDPServer.cs 912)
// with category `Unknown`, which cannot be queued (LLUDPClient.cs 517), and goes
// straight to `SyncSend` (OpenSimUDPBase.cs 343-363), which needs the private
// `m_udpSocket` (67) only `StartInbound` (201-258) creates. Every other oracle
// under `tools/` seats a `TestClient`, which is an `IClientAPI` of its own and not
// an `LLClientView` (TestClient.cs 40) and whose `SendRegionHandshake` (942-948)
// raises an event and touches no server; this row seats real `LLClientView`s, and
// without a socket the first one throws out of `AddScenePresence` before a door is
// raised. See `SequencedUdp` for the injection and for what it does not record.
//
// **A distinct circuit code per client, and it must be the same number three
// times.** `SceneHelpers.GenerateCommonAgentData` hard-codes `acd.circuitcode =
// 123` (466), so two clients built from it collide; each is overridden here, and
// the same value is passed as the fourth argument of the `LLUDPClient`
// constructor (LLUDPClient.cs 204-211) and as the last argument of the
// `LLClientView` constructor (508-509, stored at 535). All three have to agree:
// `AddScenePresence` stage 1 runs `Scene.NewUserConnection`, which registers the
// circuit (Scene.cs 4489), and stage 2's `AddNewAgent` looks it up by
// `client.CircuitCode` (3395) -- and `LLClientView.CircuitCode` (453) returns
// the constructor's value, not the `LLUDPClient`'s. A code no circuit answers
// makes `AddNewAgent` log a warning and return null at 3404, and the seating
// would record as an absent friend in every case.
//
// **Both engines are started.** `m_asyncPacketProcess` is a public field
// (LCV:326), built at 555 and started only in `LLClientView.Start()` (816-822),
// which also does `AddNewAgent` -- so `Start()` is not the door into this world.
// `JobEngine.QueueJob` returns false when `!IsRunning` (JobEngine.cs 184-185)
// and `ProcessPacketMethod` discards the return value at 786, so an unstarted
// engine makes the door's packet vanish with no diagnostic at all. Both views get
// `m_asyncPacketProcess.Start()` here and both are stopped and closed on
// dispose.
//
// **The door is entered at ProcessInPacket, which bypasses NeedValidateIDs.**
// The validation lives in `LLUDPServer`'s receive path (1327-1331), not in the
// client, and `NeedValidateIDs` is true on both 300 and 320. So the packet is
// built with `AgentData.AgentID` and `AgentData.SessionID` stamped by hand --
// the asker's own two ids for both doors -- exactly as a real client would carry
// them, and the recording says which ids they are.
//
// **The 320's Rights array is built, not left null.** `HandleGrantUserRights`
// indexes `Rights[0]` unguarded (12431-12432) and `Rights` defaults to null in
// the packet's constructor, so a grant packet built without it throws inside the
// job engine, where JobEngine.cs 248-252 logs it and continues -- and the case
// would record as a silent refusal that is not one.
//
// **Util.FireAndForgetMethod is RegressionTest, and the arrival is part of the
// recording.** Seating the friend reaches `OnMakeRootAgent` (335-350), which
// calls `StatusChange` (594-621) and can fire `Util.FireAndForget(... StatusNotify
// ...)` at 609-618. Under the default `QueueUserWorkItem` (Util.cs 193-194) that
// runs on a pool thread and races the snapshot; under RegressionTest (3379-3388,
// 3436-3439) it runs inline and the exceptions propagate. So the mode is set once
// for the whole capture, restored after it, and recorded in `env`. It also makes
// `JobEngine.QueueJob` run its worker inline (195), which is why each door costs
// a five-second `ProcessRequests` drain (m_timeout 5000 at 555) and why the
// sentinel job behind it still proves the engine was running.
//
// **The grid leg is uninterceptable and is recorded as such.**
// `FriendsSimConnector.FriendshipTerminated` (FSC:99) and `GrantRights` (112)
// are **not virtual**; both funnel into `private bool Call` (141-185) inside
// `Util.FireAndForget`, which returns true at 184 on every path, and
// `m_FriendsSimConnector` (FM:77, assigned at 179) is a plain protected field
// with no seam. A recording subclass can therefore only witness the one virtual
// member, `FriendshipOffered` (52-66), which neither door calls. So `connector`
// is empty in every case and the witness for the leg is `presence-service`: the
// `GetAgents` call the leg makes at 822 or 929 *before* it would reach the
// connector. An empty call log means the local leg answered at 1022/1049 and
// never asked; a non-empty one means it asked and the stub's empty answer held it
// at 823/930. Neither door null-tests `region` before the connector call
// (828-829, 935-938); a null region is absorbed by `Call`'s in-lambda test at
// 146-147, and `GridService.GetRegionByUUID` would answer null anyway
// (SceneHelpers.cs 270-284).
//
// **No clock sentinel.** Neither door sends an instant message, so nothing here
// carries a wall-clock stamp and the friends-module oracle's `Stamp` is not
// carried over. The arrival is cleared before the door -- `Clear` empties the one
// ordered log the door then fills -- and `arrival.packets` is what that log held
// when it was emptied. It reads **0** in all sixteen recorded cases and the zero
// is the witness: `LLClientView.OutPacket` reaches the server's `SendPacket` at
// 12970, the one route into the log, and the seating's traffic is the
// `SendRegionHandshake` that bypasses it. `SequencedUdp` carries the rest.
//
// generate writes fixtures/friends-rights/observations.json; verify recomputes
// and compares.

using System.Net;
using System.Net.Sockets;
using System.Reflection;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Nini.Config;
using OpenMetaverse;
using OpenMetaverse.Packets;
using OpenSim.Framework;
using OpenSim.Region.ClientStack.LindenUDP;
using OpenSim.Region.CoreModules.Avatar.Friends;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Services.Connectors.Friends;
using OpenSim.Services.Interfaces;
using OpenSim.Tests.Common;
using FriendInfo = OpenSim.Services.Interfaces.FriendInfo;
// The connector's own file carries this alias at `FriendsSimConnector.cs` 29:
// `OpenMetaverse` declares a `GridRegion` of its own, so the override of
// `FriendshipOffered` (52-68) names the one the base signature takes.
using GridRegion = OpenSim.Services.Interfaces.GridRegion;

public static class Program
{
    // The ids the rows use, from the same block the presence-module and
    // friends-module oracles take, so a fixture's names read the same in all
    // three. Every one of them is chosen here and none was captured: the grid is
    // a test grid of two invented avatars, which is what AGENTS.md section 4
    // asks of a fixture, and it is satisfied by construction rather than by
    // redaction.
    static readonly UUID Asker = UUID.Parse("00000000-0000-4000-8000-000000000862");
    static readonly UUID Friend = UUID.Parse("00000000-0000-4000-8000-000000000863");
    static readonly UUID Region = UUID.Parse("00000000-0000-4000-8000-000000000864");
    static readonly UUID AskerSession = UUID.Parse("00000000-0000-4000-8000-000000000865");
    static readonly UUID FriendSession = UUID.Parse("00000000-0000-4000-8000-000000000866");
    static readonly UUID FriendSecureSession = UUID.Parse("00000000-0000-4000-8000-000000000867");
    /// The stranger `grant-nofriend` asks about: on the asker's list, and not the
    /// one the packet names.
    static readonly UUID Other = UUID.Parse("00000000-0000-4000-8000-000000000868");
    static readonly UUID AskerSecureSession = UUID.Parse("00000000-0000-4000-8000-000000000869");
    static readonly IPEndPoint Remote = new IPEndPoint(IPAddress.Loopback, 999);

    /// The two circuit codes. `GenerateCommonAgentData` (SceneHelpers.cs 466)
    /// hard-codes 123 for both, so each client's own data carries one of these
    /// and the same number goes to the LLUDPClient and the LLClientView.
    const uint AskerCircuitCode = 1;
    const uint FriendCircuitCode = 2;

    /// The two viewers' login names. `LLClientView.Name` (451) is this joined with
    /// a space at 536-537, and it is what `StatusChange` and the presence cache
    /// carry, so it is an input to the recording and not a label.
    const string AskerFirst = "Q972asker";
    const string AskerLast = "Viewer";
    const string FriendFirst = "Q972friend";
    const string FriendLast = "Viewer";

    /// The two alerts, verbatim from the two doors. `SendAlertMessage`
    /// (LCV:3186-3192) is a (134) `AlertMessagePacket` with category Task, and
    /// **not** the (135) `AgentAlertMessagePacket` `SendAgentAlertMessage`
    /// (3232-3244) writes -- the distinction the review asked for, and the reason
    /// cases 5 and 12 exist: `verdict.alert` is derived from the (134)'s decoded
    /// message text and matched against these two strings.
    const string TerminateAlert = "Unable to terminate friendship on this sim.";
    const string GrantAlert = "Unable to grant rights.";

    /// The two doors, named for the module methods they raise.
    enum Door
    {
        /// `FriendsModule.RemoveFriendship` (804-832), from the viewer's 300.
        Terminate,

        /// `FriendsModule.GrantRights` (891-946), from the viewer's 320.
        Grant,
    }

    /// Where the friend is. `Here` seats them as a root agent, `Child` seats them
    /// and then flips the raw flag `LocateClientObject` (574-587) reads at 581,
    /// `Absent` does not seat them at all.
    enum Shape
    {
        Here,
        Child,
        Absent,
    }

    /// What the friends service does. `Normal` answers and records; `Refuses`
    /// answers false to every write, which both write helpers discard -- the
    /// module's `StoreRights` returns its own true at 1136 and `DeleteFriendship`
    /// its own at 1154 -- so a refusal changes the service log and the rows and
    /// nothing else.
    enum ServiceMode
    {
        Normal,
        Refuses,
    }

    /// What the service holds before the world is built. `Pair` is the two
    /// reciprocal rows both doors need; `None` is the empty list `grant-nolist`
    /// asks from; `Other` is a list that holds a stranger and not the friend,
    /// which is `grant-nofriend`.
    enum Seed
    {
        Pair,
        None,
        Other,
    }

    public static int Main(string[] args)
    {
        if (args.Length != 4 || args[0] is not ("generate" or "verify") || args[2] != "--revision"
            || args[3].Length != 40 || !args[3].All(Uri.IsHexDigit))
        {
            Console.Error.WriteLine("usage: FriendsRightsOracle generate|verify <directory> --revision <40 hex>");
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
            Console.WriteLine("friends-rights oracle: " + args[0] + " passed");
            return 0;
        }
        catch (Exception error)
        {
            Console.SetOut(report);
            File.WriteAllText(Path.Combine(AppContext.BaseDirectory, "oracle-error.log"), error.ToString());
            Console.Error.WriteLine(
                "friends-rights oracle failed: " + error.GetType().Name + "; details in scratch oracle-error.log");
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
        {
            File.WriteAllText(path, text, new UTF8Encoding(false));
            return;
        }

        // The comparison is bounded by the generated text before any of the
        // developer-supplied file is read. Two strings are equal only when their
        // UTF-8 byte counts are equal, so a fixture of another length cannot
        // match whatever it holds, and reading it first would allocate all of it
        // to learn that. `generate` writes without a BOM, so the length of the
        // file on disk is the length of the text it would have to hold. Both
        // rejections throw the same message as the comparison behind them, so
        // `verify`'s verdict does not depend on which of the three fired.
        if (!File.Exists(path))
            throw new InvalidOperationException(Path.GetFileName(path) + " differs from the C# observation");
        if (new FileInfo(path).Length != (long)Encoding.UTF8.GetByteCount(text))
            throw new InvalidOperationException(Path.GetFileName(path) + " differs from the C# observation");
        if (File.ReadAllText(path) != text)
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
            ["tool"] = "tools/friends-rights-oracle",
            ["sources"] = new JsonArray(
                "Source/OpenSim.Region.CoreModules/Avatar/Friends/FriendsModule.cs",
                "Source/OpenSim.Services.Interfaces/IFriendsService.cs",
                "Source/OpenSim.Services.Interfaces/IPresenceService.cs",
                "Source/OpenSim.Services.Connectors/Friends/FriendsSimConnector.cs",
                "Source/OpenSim.Framework/Login.cs",
                "Source/OpenSim.Framework/ThrottleOutPacketType.cs",
                "Source/OpenSim.Framework/Util.cs",
                "Source/OpenSim.Framework.Monitoring/JobEngine.cs",
                "Source/OpenSim.Framework.Monitoring/StatsManager.cs",
                "Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs",
                "Source/OpenSim.Region.ClientStack.LindenUDP/LLUDPServer.cs",
                "Source/OpenSim.Region.ClientStack.LindenUDP/LLUDPClient.cs",
                "Source/OpenSim.Region.ClientStack.LindenUDP/OpenSimUDPBase.cs",
                "Source/OpenSim.Region.Framework/Scenes/Scene.cs",
                "Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs",
                "Tests/OpenSim.Tests.Common/Helpers/ClientStackHelpers.cs",
                "Tests/OpenSim.Tests.Common/Helpers/SceneHelpers.cs",
                "Tests/OpenSim.Tests.Common/Mock/TestLLUDPServer.cs",
                "Tests/OpenSim.Tests.Common/Mock/TestClient.cs"),
            ["env"] = new JsonObject
            {
                ["openmetaverse"] = version,
                // The ids every case draws on, and the two names. A row records
                // ids by number; this is the only place a name becomes one.
                ["ids"] = Ids(),
                ["names"] = new JsonObject
                {
                    ["asker"] = AskerFirst + " " + AskerLast,
                    ["friend"] = FriendFirst + " " + FriendLast,
                },
                // Trap 2: the code each client's circuit data carries and the
                // number the LLUDPClient and the LLClientView were each built
                // with. All three agree in every case, and `flags.scenes` says
                // whether the module was registered to read any of it.
                ["circuits"] = new JsonArray(
                    new JsonObject
                    {
                        ["client"] = "asker",
                        ["code"] = (long)AskerCircuitCode,
                        ["lludpclient-argument"] = (long)AskerCircuitCode,
                        ["llclientview-argument"] = (long)AskerCircuitCode,
                    },
                    new JsonObject
                    {
                        ["client"] = "friend",
                        ["code"] = (long)FriendCircuitCode,
                        ["lludpclient-argument"] = (long)FriendCircuitCode,
                        ["llclientview-argument"] = (long)FriendCircuitCode,
                    }),
                // The rights the two doors move, read off the pin's own enum
                // rather than written here: 0, 1, 2 and 4.
                ["rights"] = new JsonObject
                {
                    ["none"] = (int)FriendRights.None,
                    ["can-see-online"] = (int)FriendRights.CanSeeOnline,
                    ["can-see-on-map"] = (int)FriendRights.CanSeeOnMap,
                    ["can-modify-objects"] = (int)FriendRights.CanModifyObjects,
                },
                // The two alerts and where each one is written from. Both are
                // `LLClientView.SendAlertMessage` (3186-3192): a (134) with
                // `AlertInfo` empty, category Task, and the text through
                // `Util.StringToBytes256` (Util.cs 2880-2883). `verdict.alert`
                // names which of the two a case wrote.
                ["alerts"] = new JsonObject
                {
                    ["terminate"] = new JsonObject
                    {
                        ["text"] = TerminateAlert,
                        ["source"] = "FriendsModule.cs 807",
                        ["packet"] = "AlertMessage",
                        ["sender"] = "LLClientView.SendAlertMessage 3186-3192",
                        // The bytes the sender writes: `Util.StringToBytes256`
                        // (2880-2883) is `Utils.StringToBytes(str, 255)`, which
                        // appends one NUL, so a 43-character text is 44 bytes
                        // and the packet is 56. `sends` carries what the pin
                        // actually wrote and this is what it should be.
                        ["message-bytes"] = Convert.ToHexString(Field(TerminateAlert)),
                    },
                    ["grant"] = new JsonObject
                    {
                        ["text"] = GrantAlert,
                        ["source"] = "FriendsModule.cs 910",
                        ["packet"] = "AlertMessage",
                        ["sender"] = "LLClientView.SendAlertMessage 3186-3192",
                        ["message-bytes"] = Convert.ToHexString(Field(GrantAlert)),
                        // The grant's alert is the one that *returns*: 911 leaves
                        // the method, so nothing after it is reached and the leg
                        // is never asked. The terminate's at 807 has no return
                        // and the door continues to 810.
                        ["returns"] = true,
                    },
                },
                // The two doors, their wire packets and the handlers behind them.
                // `type` is OpenMetaverse's `PacketType` value, which is the
                // wire number plus 0x10000.
                ["doors"] = new JsonObject
                {
                    ["remove-friendship"] = new JsonObject
                    {
                        ["method"] = "FriendsModule.RemoveFriendship 804-832",
                        ["packet"] = "TerminateFriendship",
                        ["type"] = (int)PacketType.TerminateFriendship,
                        ["length"] = 58,
                        ["handler"] = "LLClientView.HandlerTerminateFriendship 9175-9181",
                        ["subscription"] = "LLClientView.cs 8549, static, doasync",
                        ["sender"] = "LLClientView.SendTerminateFriend 4167-4174",
                    },
                    ["grant-rights"] = new JsonObject
                    {
                        ["method"] = "FriendsModule.GrantRights 891-946",
                        ["packet"] = "GrantUserRights",
                        ["type"] = (int)PacketType.GrantUserRights,
                        ["length"] = 63,
                        ["handler"] = "LLClientView.HandleGrantUserRights 12427-12433",
                        ["subscription"] = "LLClientView.cs 8730, static, doasync",
                        ["sender"] = "LLClientView.SendChangeUserRights 13438-13452",
                    },
                },
                // Every send both doors make goes out with the Task category:
                // 3191, 4173, 3461, 3477 and 13452 all pass
                // `ThrottleOutPacketType.Task`. -1 is `Unknown`, which is why the
                // friends-module oracle's 254 never reached a queue.
                ["category"] = new JsonObject
                {
                    ["name"] = ThrottleOutPacketType.Task.ToString(),
                    ["value"] = (int)ThrottleOutPacketType.Task,
                },
                // Trap 8, once rather than sixteen times.
                ["connector"] = new JsonObject
                {
                    ["calls"] = "empty in every case",
                    ["reason"] = "FriendsSimConnector.FriendshipTerminated (99) and GrantRights (112) are not "
                        + "virtual; both funnel into `private bool Call` (141-185) inside Util.FireAndForget, "
                        + "which returns true at 184 on every path, and m_FriendsSimConnector (FriendsModule.cs "
                        + "77, assigned at 179) is a plain protected field. The one virtual member, "
                        + "FriendshipOffered (52-66), is not called by either door. The witness for the leg is "
                        + "presence-service: GetAgents at 822 or 929 is asked before the connector would be "
                        + "reached, and an empty answer holds the leg at 823 or 930.",
                    ["region"] = "GridService.GetRegionByUUID would answer null in any case "
                        + "(SceneHelpers.cs 270-284), and Call tests the region itself at 146-147.",
                },
                // Trap 7: set once for the whole capture and restored after it.
                ["fire-and-forget"] = null,
            },
            ["cases"] = new JsonArray(),
        };

        var cases = (JsonArray)document["cases"];
        FireAndForgetMethod previous = Util.FireAndForgetMethod;
        Util.FireAndForgetMethod = FireAndForgetMethod.RegressionTest;
        document["env"]["fire-and-forget"] = Util.FireAndForgetMethod.ToString();
        try
        {
            foreach (Case item in Table())
                cases.Add(Run(item));
        }
        finally
        {
            Util.FireAndForgetMethod = previous;
        }
        return document;
    }

    /// One recorded case. `Seed` is what the service holds before the world is
    /// built and the arrival caches; `From`/`To` are the rights a grant moves and,
    /// for a termination, the flags the pair was seeded with; `Overrides` is the
    /// one synthetic arrangement -- a protected virtual write answered false from
    /// the subclass -- and `Registered` is the other, the module never added to
    /// the region so neither delegate is subscribed.
    sealed record Case(
        string Name,
        Door Door,
        Shape Shape = Shape.Here,
        Seed Seed = Seed.Pair,
        ServiceMode Mode = ServiceMode.Normal,
        int From = (int)FriendRights.CanSeeOnline,
        int To = (int)FriendRights.None,
        bool Overrides = false,
        bool Registered = true);

    /// The case table: the five terminations and nine grants the review asked
    /// for, then the two null-handler rows, which cost one boolean each and are
    /// recorded because a (300) or a (320) that reaches a client with no module
    /// behind it is a different nothing from one the module refused.
    static Case[] Table() =>
    [
        // Termination, FriendsModule.RemoveFriendship (804-832).
        new("terminate-here", Door.Terminate),
        new("terminate-child", Door.Terminate, Shape.Child),
        new("terminate-absent", Door.Terminate, Shape.Absent),
        // The service answers both deletes with false and `DeleteFriendship`
        // still returns its own true at 1154, so 806's test passes and the door
        // continues; `RecacheFriends` at 810 then reinstalls the rows the refused
        // delete left in the store.
        new("terminate-service-refuses", Door.Terminate, Mode: ServiceMode.Refuses),
        // Synthetic: `DeleteFriendship` (1150-1155) is protected virtual and the
        // subclass answers false after calling the base, so 807's alert fires.
        // There is no early return, so 810, 812 and the leg all still run.
        new("terminate-alert", Door.Terminate, Overrides: true),

        // Grant, FriendsModule.GrantRights (891-946). `here` moves the online
        // bit down, so 1037's `(newRights & 1) == 1` fails and the friend gets
        // the (323).
        new("grant-here", Door.Grant, From: 1, To: 0),
        // The other crossing of bit 0, which is the one that produces the (322):
        // 1037's test holds and 1038 sends. A move across a *different* bit --
        // CanSeeOnMap, bit 1 -- would produce no notice at all, because 1034
        // masks with CanSeeOnline alone, so this case is 0 to 1 and not 2 to 3.
        new("grant-other-bit", Door.Grant, From: 0, To: 1),
        // The same value granted again: 1033's XOR is 0, so neither the notice at
        // 1037-1040 nor the (321) at 1044 is written, and only 919's echo goes.
        new("grant-no-change", Door.Grant, From: 1, To: 1),
        new("grant-child", Door.Grant, Shape.Child, From: 1, To: 0),
        new("grant-absent", Door.Grant, Shape.Absent, From: 1, To: 0),
        // As the termination's, against `StoreRights` (1133-1137), whose base
        // returns its own true at 1136.
        new("grant-service-refuses", Door.Grant, Mode: ServiceMode.Refuses, From: 1, To: 0),
        // Synthetic, and the asymmetric one: 910's alert is followed by 911's
        // `return`, so 919's echo and the whole leg are never reached.
        new("grant-alert", Door.Grant, Overrides: true, From: 1, To: 0),
        // The two gates above the door. 900-901 answers on an empty list and
        // 904-905 (with 942-945) on a list that does not hold the friend; neither
        // writes and neither sends.
        new("grant-nolist", Door.Grant, Seed: Seed.None, From: 1, To: 0),
        new("grant-nofriend", Door.Grant, Seed: Seed.Other, From: 1, To: 0),

        // The two null-handler rows: `module.AddRegion(scene)` is skipped, so
        // OnNewClient never runs, `OnTerminateFriendship`/`OnGrantUserRights` are
        // never subscribed and the handler's `?.Invoke` (9180, 12430) is a no-op.
        // The packet is still dispatched -- `m_staticHandlers` is static, so
        // ProcessPacketMethod finds it and returns true at 792 -- and
        // `flags.scenes` reads 0.
        new("terminate-no-handler", Door.Terminate, Registered: false),
        new("grant-no-handler", Door.Grant, Registered: false),
    ];

    static JsonArray Ids()
    {
        var ids = new JsonArray();
        foreach ((string name, UUID id) in new (string, UUID)[]
                 {
                     ("asker", Asker), ("friend", Friend), ("region", Region),
                     ("asker-session", AskerSession), ("friend-session", FriendSession),
                     ("asker-secure-session", AskerSecureSession), ("friend-secure-session", FriendSecureSession),
                     ("other", Other),
                 })
        {
            ids.Add(new JsonObject { ["name"] = name, ["id"] = id.ToString() });
        }
        return ids;
    }

    /// One case: a world of its own, the arrangement, the door, and everything
    /// the pin did with it. The log is cleared before the door so it holds only
    /// the door's rows, and `arrival.packets` is the count it held beforehand --
    /// 0 in every recorded case, `SequencedUdp`'s comment saying why.
    static JsonObject Run(Case item)
    {
        using var world = World.Open(item);
        JsonObject arrival = world.Arrival;
        world.Clear();
        world.Raise(item);
        return world.Record(item, arrival);
    }

    #region The doors

    /// 300, 58 bytes: 10 of header, `AgentData` (32) and `ExBlock` (16). The two
    /// ids the handler's `NeedValidateIDs` would have checked (1327-1331) are the
    /// asker's own, because `ProcessInPacket` bypasses that check, and the one
    /// field the handler reads (9178) is `ExBlock.OtherID`.
    static TerminateFriendshipPacket TerminatePacket()
    {
        var packet = new TerminateFriendshipPacket();
        packet.AgentData.AgentID = Asker;
        packet.AgentData.SessionID = AskerSession;
        packet.ExBlock.OtherID = Friend;
        return packet;
    }

    /// 320, 63 bytes: 10 of header, `AgentData` (32) and a `Rights` variable
    /// block (1 of count + 16 + 4). `Rights` is null in the constructor and
    /// 12431 indexes `Rights[0]` unguarded, so the one block is built here.
    static GrantUserRightsPacket GrantPacket(int rights)
    {
        var packet = new GrantUserRightsPacket();
        packet.AgentData.AgentID = Asker;
        packet.AgentData.SessionID = AskerSession;
        packet.Rights =
        [
            new GrantUserRightsPacket.RightsBlock
            {
                AgentRelated = Friend,
                RelatedRights = rights,
            },
        ];
        return packet;
    }

    /// A variable-length text field as a viewer's client writes it: the UTF-8
    /// bytes and a single NUL. Both readers the pin uses drop one trailing byte
    /// before decoding -- `Util.FieldToString` (Util.cs 1680-1707) and
    /// `OpenMetaverse.Utils.BytesToString` -- so text plus a NUL is what
    /// round-trips.
    static byte[] Field(string text)
    {
        byte[] utf8 = Encoding.UTF8.GetBytes(text);
        byte[] field = new byte[utf8.Length + 1];
        Array.Copy(utf8, field, utf8.Length);
        field[utf8.Length] = 0;
        return field;
    }

    #endregion

    #region The wire

    /// The datagram a packet becomes on its way out, by the pin's own two steps:
    /// `ToBytes` sets the zerocoded flag and leaves the body alone, and the send
    /// path then zero-encodes it and keeps the coded form only while that is no
    /// longer than the raw one, clearing the flag when it is longer
    /// (LLUDPServer.cs 763-835). Copied from the presence-module oracle so the
    /// fixtures' inputs are the same derivation.
    ///
    /// `dest` is twice the source because `ZeroEncode` writes a two-byte escape
    /// for each isolated zero and never shrinks anything. The flag is cleared on
    /// a copy and not on what `ToBytes` returned, which may be a pooled buffer.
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

    /// The node a packet is recorded as: its identity, its length, its datagram,
    /// and whatever the type decodes to. `Wire` runs first because `ToBytes` is
    /// what fills the header the length comes from.
    static JsonObject PacketNode(Packet packet, JsonObject decoded)
    {
        string bytes = Wire(packet);
        var node = new JsonObject
        {
            ["name"] = packet.Type.ToString(),
            ["type"] = (int)packet.Type,
            ["length"] = packet.Length,
            ["bytes"] = bytes,
        };
        foreach ((string key, JsonNode value) in decoded)
            node[key] = value.DeepClone();
        return node;
    }

    /// The fields the five packets this row can write decode to, read off the
    /// packet object the pin built and not off its bytes. `fixtures/oracle/packet/`
    /// holds the geometry of each and `crates/ferroan-protocol/tests/
    /// oracle_fixtures.rs` 345-362 re-encodes it and compares bytes; neither
    /// decodes `ExBlock.OtherID` or `Rights[0]`, and that is the gap this
    /// recording fills. Anything else returns null and the row carries no
    /// `fields`, so an unexpected packet type names itself in `name` and is
    /// visible rather than silently undecoded.
    static JsonObject Fields(Packet packet)
    {
        switch (packet)
        {
            case TerminateFriendshipPacket terminate:
                return new JsonObject
                {
                    ["agent-id"] = terminate.AgentData.AgentID.ToString(),
                    ["session-id"] = terminate.AgentData.SessionID.ToString(),
                    ["other-id"] = terminate.ExBlock.OtherID.ToString(),
                };
            case ChangeUserRightsPacket changed:
            {
                var blocks = new JsonArray();
                foreach (ChangeUserRightsPacket.RightsBlock block in changed.Rights)
                {
                    blocks.Add(new JsonObject
                    {
                        ["agent-related"] = block.AgentRelated.ToString(),
                        ["related-rights"] = block.RelatedRights,
                    });
                }
                return new JsonObject
                {
                    ["agent-id"] = changed.AgentData.AgentID.ToString(),
                    ["rights"] = blocks,
                };
            }
            case OnlineNotificationPacket online:
            {
                // The (322)'s `AgentBlock` list, built at 3448-3459.
                var agents = new JsonArray();
                foreach (OnlineNotificationPacket.AgentBlockBlock block in online.AgentBlock)
                    agents.Add(block.AgentID.ToString());
                return new JsonObject { ["agents"] = agents };
            }
            case OfflineNotificationPacket offline:
            {
                // The (323)'s, built at 3467-3475.
                var agents = new JsonArray();
                foreach (OfflineNotificationPacket.AgentBlockBlock block in offline.AgentBlock)
                    agents.Add(block.AgentID.ToString());
                return new JsonObject { ["agents"] = agents };
            }
            case AlertMessagePacket alert:
                return new JsonObject
                {
                    // The pin's own reader, which drops the trailing byte
                    // (Util.cs 1707). The bytes are recorded beside it, so a
                    // reader that disagrees is visible against them.
                    ["message"] = Util.FieldToString(alert.AlertData.Message),
                    ["message-bytes"] = Convert.ToHexString(alert.AlertData.Message),
                    ["alerts"] = alert.AlertInfo.Length,
                };
            default:
                return null;
        }
    }

    #endregion

    #region The world

    /// One region's two friendship doors on the pin's own client stack: two real
    /// viewers, each over its own sequenced test server, the module seeded through
    /// its own protected fields, and a recording friends service, presence service
    /// and sim connector. One world per case, so no case inherits another's
    /// registrations, packets, service answers or cache.
    sealed class World : IDisposable
    {
        public readonly Scene Scene;
        public readonly SequencedUdp AskerUdp;
        public readonly SequencedUdp FriendUdp;
        public readonly LLClientView AskerView;
        public readonly LLClientView FriendView;

        /// The friend's presence, seated after the world is built because the
        /// arrangement runs on the world's own scene. Null in the absent shape.
        /// The asker holds none: see the comment at its seat.
        public ScenePresence FriendPresence;
        public readonly RecordingFriends Service;
        public readonly StubPresence Presence;
        public readonly RecordingConnector Connector;
        public readonly SeededFriendsModule Module;

        /// **One ordered log of every send both viewers made.** Each row is taken
        /// at `TestLLUDPServer.SendPacket`, so the sequence number is the order
        /// the pin ran in and not two per-server orders interleaved afterwards,
        /// and `Client` says which of the two servers carried it. This is what
        /// the fourth FIX asks for: the packet each door wrote, in order, per
        /// client, with its bytes.
        public readonly List<Send> Sends = new();

        /// One entry of that log. `To` is the `LLUDPClient` the pin passed, which
        /// is read for its `AgentID` and recorded beside the server's own owner
        /// name so a server and a client that disagreed would show.
        public readonly record struct Send(int Seq, string Client, LLUDPClient To, Packet Packet, ThrottleOutPacketType Category);

        /// The datagram the door went in as, and the fields it decoded to. A
        /// replay that built its own input would prove only that Ferroan's encoder
        /// and decoder agree with each other.
        public JsonObject LastInput;

        /// What the arrival left behind, taken before `Clear` and recorded beside
        /// the door's own.
        public JsonObject Arrival { get; private set; }

        public static World Open(Case item)
        {
            Scene scene = new SceneHelpers().SetupScene("FriendsRightsOracle", Region, 1000, 1000);

            // Two servers, one per viewer. Trap 1: `SendPacket` (62-67) ignores
            // its `udpClient` argument, so the per-client story can only come
            // from which server recorded the send. Both add the same scene, which
            // `AddScene` (519-534) allows -- its guard is on the server's own
            // `Scene` field, and the second `RegisterStat` (408-433) answers false
            // on the duplicate name without throwing.
            SequencedUdp askerUdp = new("asker", scene.AuthenticateHandler);
            askerUdp.AddScene(scene);
            SequencedUdp friendUdp = new("friend", scene.AuthenticateHandler);
            friendUdp.AddScene(scene);

            // Trap 2: `GenerateCommonAgentData` hard-codes circuitcode 123, so
            // each client's data carries its own code and the same number goes to
            // the LLUDPClient (fourth argument, 204-211) and the LLClientView
            // (last argument, 508-509). `AddNewAgent` looks the circuit up by
            // `client.CircuitCode` (Scene.cs 3395) and that property (453) is the
            // constructor's, not the client's.
            AgentCircuitData askerCircuit = Circuit(Asker, AskerSession, AskerSecureSession, AskerCircuitCode, AskerFirst, AskerLast);
            AgentCircuitData friendCircuit = Circuit(Friend, FriendSession, FriendSecureSession, FriendCircuitCode, FriendFirst, FriendLast);

            var askerClient = new LLUDPClient(askerUdp, askerUdp.ThrottleRates, askerUdp.Throttle, AskerCircuitCode, Asker, Remote, 0, 0);
            var friendClient = new LLUDPClient(friendUdp, friendUdp.ThrottleRates, friendUdp.Throttle, FriendCircuitCode, Friend, Remote, 0, 0);

            var askerView = new LLClientView(
                scene, askerUdp, askerClient,
                new AuthenticateResponse { Authorised = true, LoginInfo = new Login { First = AskerFirst, Last = AskerLast, SecureSession = AskerSecureSession } },
                Asker, AskerSession, AskerCircuitCode);
            var friendView = new LLClientView(
                scene, friendUdp, friendClient,
                new AuthenticateResponse { Authorised = true, LoginInfo = new Login { First = FriendFirst, Last = FriendLast, SecureSession = FriendSecureSession } },
                Friend, FriendSession, FriendCircuitCode);

            // Trap 3: the engine each packet's job is queued on. `Start()` only
            // sets the flag and the cancellation source (JobEngine.cs 83-94); the
            // worker comes from QueueJob's own spawn (193-197). Without it
            // QueueJob returns false and drops the job (184-185), which
            // ProcessPacketMethod discards (786) and the case would record as an
            // empty answer with no diagnostic. `LLClientView.Start()` (816-822)
            // does both this and `AddNewAgent`, and the second is the seating, so
            // only the first is called.
            askerView.m_asyncPacketProcess.Start();
            friendView.m_asyncPacketProcess.Start();

            var service = new RecordingFriends();
            service.Refuse = item.Mode == ServiceMode.Refuses;
            SeedService(service, item);

            var presence = new StubPresence();
            var connector = new RecordingConnector();
            var module = new SeededFriendsModule(service, presence, connector, item.Overrides);

            var world = new World(
                scene, askerUdp, friendUdp, askerView, friendView, service, presence, connector, module);
            askerUdp.World = world;
            friendUdp.World = world;

            // The pin's own wiring (202-216): the scene is added, the module
            // registers itself as the region's IFriendsModule and the four events
            // are subscribed. OnNewClient (352-373) is what subscribes the two
            // doors and what caches the list at 372. The two null-handler rows
            // skip it, and `flags.scenes` reads 0 for them. `Registered` gates
            // three things in this method and not one -- this, the asker's
            // arrival below, and the friend's seating further down -- because a
            // case whose two handlers are never subscribed has no leg for a
            // friend to be seated on, and `presence.friend.present` records the
            // consequence per case instead of leaving `shape` to imply it.
            if (item.Registered)
                module.AddRegion(scene);

            // The asker's arrival, raised here because the asker is a connected
            // viewer and not a presence in this world and nothing else raises it
            // for it. OnNewClient subscribes the doors and caches the list at 372,
            // which is what 899 and 904 then read.
            if (item.Registered)
                scene.EventManager.TriggerOnNewClient(askerView);

            // The asker holds **no** ScenePresence, and that is the arrangement
            // and not a shortcut. Neither door reads one: 804-832 and 891-946 take
            // the asker only as the `client` the alert, the echo and the (321) go
            // to, and the only lookup either makes is `LocateClientObject`
            // (574-587) against the **friend**. Seating the asker would also add
            // an arrival (322) and an `online-cache` row through
            // `LocalStatusNotification` (1056-1073), which is a third fact about
            // the harness and not about the doors.
            //
            // The friend's arrival is **not** raised here. `AddScenePresence`
            // enters `IntroduceClientToScene` (571-584), whose stage 2 is
            // `scene.AddNewAgent(client, PresenceType.User)` (581), and
            // `AddNewAgent` raises `EventManager.TriggerOnNewClient` itself at
            // Scene.cs 3466 when the presence is really new -- and
            // `TriggerOnClientLogin` at 3469, which is what fills
            // `m_NeedsToNotifyStatus` and so what makes the arrival's
            // `StatusChange` (335-350, 594-621) run at all.
            // `Registered` gates the seating too. Seating the friend with no
            // module added would contribute `CompleteMovement`'s
            // `SendRegionHandshake` at ScenePresence.cs 2439 -- which this log
            // cannot see -- and nothing else, because 2611-2618 null-tests
            // `RequestModuleInterface<IFriendsModule>()` and a scene the module
            // was never added to answers null there.
            world.FriendPresence = item.Registered && item.Shape != Shape.Absent
                ? SceneHelpers.AddScenePresence(scene, friendView, friendCircuit)
                : null;
            if (world.FriendPresence is not null && item.Shape == Shape.Child)
                world.FriendPresence.IsChildAgent = true;
            world.Arrival = world.SnapshotArrival();
            return world;
        }

        /// The circuit data one client is seated with. `GenerateCommonAgentData`
        /// (458-474) supplies the rest, including the `AvatarAppearance`
        /// `CreateAndAddChildScenePresence` (3436) consumes and nulls at 3437.
        static AgentCircuitData Circuit(
            UUID agent, UUID session, UUID secure, uint code, string first, string last)
        {
            AgentCircuitData acd = SceneHelpers.GenerateAgentData(agent);
            acd.SessionID = session;
            acd.SecureSessionID = secure;
            acd.circuitcode = code;
            acd.firstname = first;
            acd.lastname = last;
            return acd;
        }

        /// The service's state before the world is built. It records no call,
        /// because no call was made; `CacheFriends` (383-406) reads it during the
        /// arrival and that call is recorded there.
        static void SeedService(RecordingFriends service, Case item)
        {
            switch (item.Seed)
            {
                case Seed.None:
                    return;
                case Seed.Pair:
                    // Both rows, so the reciprocal join in the service answers a
                    // real `TheirFlags` rather than the -1 of a missing one, and
                    // so `StatusChange` (603) has a row whose `TheirFlags != -1`
                    // to test. The flags are the case's `From`, which is the value
                    // the asker's own row carries when the door starts.
                    service.Seed(Asker, Friend, item.From);
                    service.Seed(Friend, Asker, item.From);
                    break;
                case Seed.Other:
                    service.Seed(Asker, Other, item.From);
                    service.Seed(Other, Asker, item.From);
                    break;
            }
        }

        World(Scene scene, SequencedUdp askerUdp, SequencedUdp friendUdp, LLClientView askerView,
            LLClientView friendView, RecordingFriends service, StubPresence presence,
            RecordingConnector connector, SeededFriendsModule module)
        {
            Scene = scene;
            AskerUdp = askerUdp;
            FriendUdp = friendUdp;
            AskerView = askerView;
            FriendView = friendView;
            Service = service;
            Presence = presence;
            Connector = connector;
            Module = module;
        }

        public void Dispose()
        {
            // Each view stopped and closed on its own, so one throwing does not
            // leave the other running. The recorded packets are already taken.
            foreach (LLClientView view in new[] { AskerView, FriendView })
            {
                try
                {
                    view.m_asyncPacketProcess.Stop();
                }
                catch (Exception)
                {
                }
                try
                {
                    view.Close(false, true);
                }
                catch (Exception)
                {
                }
            }

            // The two injected sockets last, and each on its own: sixteen cases
            // would otherwise leave thirty-two of them open for the life of the
            // process.
            foreach (SequencedUdp udp in new[] { AskerUdp, FriendUdp })
            {
                try
                {
                    udp.Close();
                }
                catch (Exception)
                {
                }
            }
        }

        /// The requests, the caches and the count of the ordered log `Clear` is
        /// about to empty. `packets` reads **0** in all sixteen recorded cases,
        /// and that zero is the witness: the log is filled at `SendPacket` alone,
        /// which `OutPacket` reaches at 12970, and the seating's traffic is the
        /// `SendRegionHandshake` that bypasses it -- so nothing routable preceded
        /// the door and every row the log holds is the door's.
        JsonObject SnapshotArrival() => new()
        {
            ["service"] = Service.Calls(),
            ["presence-service"] = Presence.Calls(),
            ["cache"] = Module.CacheRows(),
            ["online-cache"] = Module.OnlineRows(),
            ["packets"] = Sends.Count,
        };

        /// Called before the door so the case records only its own.
        public void Clear()
        {
            AskerUdp.PacketsSent.Clear();
            AskerUdp.CategoriesSent.Clear();
            FriendUdp.PacketsSent.Clear();
            FriendUdp.CategoriesSent.Clear();
            Sends.Clear();
            Service.Reset();
            Presence.Reset();
            Connector.Reset();
            LastInput = null;
        }

        /// One door, through ProcessInPacket (12990) and the asker's own job
        /// engine, then the sentinel that proves the job ran.
        public void Raise(Case item)
        {
            Packet packet;
            JsonObject decoded;
            if (item.Door == Door.Terminate)
            {
                packet = TerminatePacket();
                decoded = new JsonObject
                {
                    ["agent-id"] = Asker.ToString(),
                    ["session-id"] = AskerSession.ToString(),
                    ["other-id"] = Friend.ToString(),
                };
            }
            else
            {
                packet = GrantPacket(item.To);
                var blocks = new JsonArray();
                blocks.Add(new JsonObject
                {
                    ["agent-related"] = Friend.ToString(),
                    ["related-rights"] = item.To,
                });
                decoded = new JsonObject
                {
                    ["agent-id"] = Asker.ToString(),
                    ["session-id"] = AskerSession.ToString(),
                    ["rights"] = blocks,
                };
            }
            LastInput = PacketNode(packet, decoded);
            AskerView.ProcessInPacket(packet);
            Wait();
        }

        /// The job the packet was queued on, then a sentinel. One worker takes the
        /// queue in order (JobEngine.cs 218-261), so the sentinel firing proves
        /// the packet's job ran to completion -- including the part whose
        /// exception the worker caught and logged (248-252) -- and was not
        /// dropped at 184-185. Under RegressionTest the worker runs inline
        /// (Util.cs 3436-3439), so by the time ProcessInPacket returns the door
        /// has already run and this proves only that the engine was running.
        void Wait()
        {
            using var done = new ManualResetEventSlim(false);
            if (!AskerView.m_asyncPacketProcess.QueueJob("friends-rights-oracle-sentinel", () => done.Set()))
                throw new InvalidOperationException("the asker's job engine refused the sentinel job");
            if (!done.Wait(TimeSpan.FromSeconds(30)))
                throw new TimeoutException("the sentinel job never ran");
        }

        /// Everything one case observed, after the door.
        public JsonObject Record(Case item, JsonObject arrival)
        {
            JsonArray sends = SendsNode();
            JsonArray presenceCalls = Presence.Calls();
            var rights = new JsonObject { ["from"] = item.From };
            // A termination moves no rights, so `to` is null on those and a grant
            // always carries the value it moved to. Written out rather than
            // ternary'd because `int` and `int?` share no best common type that
            // `JsonNode` converts from implicitly.
            rights["to"] = item.Door == Door.Grant ? item.To : null;
            var overrides = new JsonArray();
            if (item.Overrides)
                overrides.Add(item.Door == Door.Terminate ? "delete-friendship" : "store-rights");
            return new JsonObject
            {
                ["case"] = item.Name,
                ["door"] = item.Door == Door.Terminate ? "remove-friendship" : "grant-rights",
                ["shape"] = item.Shape.ToString().ToLowerInvariant(),
                // Where each of the two was, read off the scene after the
                // arrangement. `shape` is what the table asked for and this is
                // what the pin shows: the asker is a connected viewer and not a
                // presence in every case, and `child` and `absent` differ here
                // and nowhere else the two doors can see. Both halves are reads
                // and not literals -- `GetScenePresence` answers null for the
                // asker wherever the arrangement left it unseated, so the field
                // witnesses that and a harness that seated the asker by accident
                // would say so here.
                ["presence"] = new JsonObject
                {
                    ["asker"] = PresenceRow(Scene.GetScenePresence(Asker)),
                    ["friend"] = PresenceRow(FriendPresence),
                },
                ["seed"] = item.Seed.ToString().ToLowerInvariant(),
                ["service-mode"] = item.Mode.ToString().ToLowerInvariant(),
                ["overrides"] = overrides,
                ["registered"] = item.Registered,
                ["rights"] = rights,
                ["in"] = LastInput,
                ["arrival"] = arrival,
                ["sends"] = sends,
                ["service"] = Service.Calls(),
                ["rows"] = Service.Rows(),
                ["presence-service"] = presenceCalls,
                ["connector"] = Connector.Calls(),
                ["cache"] = Module.CacheRows(),
                ["online-cache"] = Module.OnlineRows(),
                ["flags"] = Module.Flags(),
                ["verdict"] = Verdict(sends, presenceCalls),
            };
        }

        /// **The summary, every field derived from the observations above and
        /// none of them a label from the table.** `sent` is one entry per row,
        /// `<client>:<packet>`, in the order they went; `alert` names which of the
        /// two texts a (134) carried; `friend-notified` says whether any row went
        /// to the friend at all, which is what separates a leg that was reached
        /// and wrote nothing (grant-no-change) from one that was never reached
        /// (grant-alert, grant-nolist, grant-nofriend, the two no-handler rows);
        /// and `leg` follows from the other two: `grid` when the door asked
        /// `GetAgents`, `local` when it did not and the friend was written to, and
        /// `silent` when it did neither.
        static JsonObject Verdict(JsonArray sends, JsonArray presence)
        {
            var sent = new JsonArray();
            bool friendNotified = false;
            string alert = null;
            foreach (JsonNode node in sends)
            {
                JsonObject row = (JsonObject)node;
                string client = (string)row["client"];
                string name = (string)row["name"];
                sent.Add(client + ":" + name);
                if (client == "friend")
                    friendNotified = true;
                if (name == "AlertMessage" && row["fields"] is JsonObject fields
                    && fields["message"] is JsonNode message)
                {
                    string text = message.GetValue<string>();
                    alert = text == TerminateAlert
                        ? "terminate"
                        : text == GrantAlert ? "grant" : "unknown";
                }
            }
            string leg = presence.Count > 0 ? "grid" : friendNotified ? "local" : "silent";
            return new JsonObject
            {
                ["packets"] = sent.Count,
                ["sent"] = sent,
                ["alert"] = alert,
                ["friend-notified"] = friendNotified,
                ["leg"] = leg,
            };
        }

        /// The two halves of the send log, in the order the pin sent, each written
        /// as its own datagram with the fields its type decodes to.
        JsonArray SendsNode()
        {
            var sends = new JsonArray();
            foreach (Send send in Sends)
            {
                JsonObject fields = Fields(send.Packet);
                var row = new JsonObject
                {
                    ["seq"] = send.Seq,
                    ["client"] = send.Client,
                    ["id"] = send.To.AgentID.ToString(),
                    ["name"] = send.Packet.Type.ToString(),
                    ["type"] = (int)send.Packet.Type,
                    ["category"] = (int)send.Category,
                    ["length"] = send.Packet.Length,
                    ["bytes"] = Wire(send.Packet),
                };
                if (fields is not null)
                    row["fields"] = fields;
                sends.Add(row);
            }
            return sends;
        }

        /// Called by each server's `SendPacket` override, which runs the base
        /// first so `PacketsSent` and `CategoriesSent` keep their indices.
        public void NoteSend(string client, LLUDPClient to, Packet packet, ThrottleOutPacketType category) =>
            Sends.Add(new Send(Sends.Count, client, to, packet, category));

        static JsonObject PresenceRow(ScenePresence presence) => presence is null
            ? new JsonObject { ["present"] = false }
            : new JsonObject
            {
                ["present"] = true,
                ["child"] = presence.IsChildAgent,
                ["deleted"] = presence.IsDeleted,
            };
    }

    /// `TestLLUDPServer` with one override and one owner. The construction is
    /// `ClientStackHelpers.AddUdpServer` (83-92) line for line -- the same five
    /// arguments to the same constructor (TestLLUDPServer.cs 50-54), including the
    /// empty `IniConfigSource` the one-argument overload builds at 80 and this one
    /// forwards at 88, and the same
    /// `AddScene`, which `LLUDPServer` declares at 519 and `TestLLUDPServer` does
    /// not override. `SendPacket` is `public override` at 62-67 with five
    /// parameters, records the packet and the category and does not call the base,
    /// so nothing is enqueued and no datagram is split; this override runs the base
    /// first and then hands the client, the packet and the category to the world's
    /// one ordered log. `LLClientView.OutPacket` reaches it at 12970, which is the
    /// one place all five of these packets go out through.
    ///
    /// **`SendAckImmediate` (56-60) is deliberately not overridden.** It is a
    /// different boundary -- it records an ack packet and the `Unknown` category
    /// and never touches the world -- and no case here raises one, because neither
    /// viewer acknowledges anything: nothing is enqueued for it to acknowledge. The
    /// fixture carrying no ack rows is the witness for that, and a port that acked
    /// would still look identical here, which is a limit of this row and not a
    /// claim.
    ///
    /// **Each server carries a socket of its own, injected into a private field.**
    /// `SendRegionHandshake` is the one send the pin does not route through
    /// `SendPacket`: it builds its own buffer (LLClientView.cs 941) and calls the
    /// *three*-argument `SendUDPPacket` (LLUDPServer.cs 912 -- not virtual, and not
    /// the five-argument one `TestLLUDPServer` overrides at 75-80) with category
    /// `Unknown`, which `EnqueueOutgoing` (LLUDPClient.cs 513-528) cannot queue
    /// because its index is negative, so it goes straight to `SendPacketFinal`
    /// (1077) and `SyncSend` (OpenSimUDPBase.cs 343-363), which needs
    /// `m_udpSocket` -- the private field (67) only `StartInbound` (201-258)
    /// creates. `CompleteMovement` calls it at ScenePresence.cs 2439, so every
    /// seating does, and without a socket the first one throws
    /// `NullReferenceException` out of `AddScenePresence` before a door is ever
    /// raised. Every other oracle under `tools/` seats a `TestClient`, which is an
    /// `IClientAPI` of its own and not an `LLClientView` (TestClient.cs 40) and
    /// whose `SendRegionHandshake` (942-948) raises an event and touches no
    /// server. The socket is injected rather than made by `StartInbound`
    /// because this harness never starts the server, and `StartInbound` would
    /// bind `IPAddress.Any` and start a receive task per server for a socket
    /// nothing ever reads: `tools/object-buy-oracle/Program.cs` (1349-1355) set
    /// that precedent and the money oracle before it.
    ///
    /// **Those datagrams are neither recorded nor counted.** `SendPacket` is the
    /// boundary the one ordered log hangs on and the three-argument path bypasses
    /// it, so `arrival.packets` counts the `SendPacket`-routed sends and nothing
    /// else. They are the arrival's and not the door's, and every packet the two
    /// doors write is small and leaves through `OutPacket` (12895-12971) to
    /// `SendPacket` at 12970, so no door row is lost; the limit is stated here, in
    /// the tool's README and in the fixture's rather than left to be discovered.
    sealed class SequencedUdp : TestLLUDPServer
    {
        /// Which of the two viewers this server belongs to. It is set before the
        /// world is built and nothing sends in that window.
        public readonly string Owner;

        /// Set once the world exists, because the world takes the servers and the
        /// servers take the world. Null only between the two constructions.
        public World World;

        /// The socket this server sends from, bound to loopback on an ephemeral
        /// port and closed with the world. `SyncSend` asks nothing more of it than
        /// a bound socket, and the endpoint it writes to is `Program.Remote`.
        public readonly Socket Socket;

        public SequencedUdp(string owner, AgentCircuitManager circuitManager)
            : base(IPAddress.Any, 0, 0, new IniConfigSource(), circuitManager)
        {
            Owner = owner;
            Socket = BoundSocket();
            // The field is OpenSimUDPBase's private one (67), so the walk has to
            // leave this class. Nothing reassigns it between here and the first
            // send: only `StartInbound` (209) creates one and only `StopInbound`
            // (279) clears it, and neither is called.
            SetField(this, "m_udpSocket", Socket);
        }

        public override void SendPacket(
            LLUDPClient udpClient, Packet packet, ThrottleOutPacketType category,
            bool allowSplitting, UnackedPacketMethod method)
        {
            base.SendPacket(udpClient, packet, category, allowSplitting, method);
            World?.NoteSend(Owner, udpClient, packet, category);
        }

        public void Close()
        {
            Socket.Dispose();
        }

        static Socket BoundSocket()
        {
            Socket socket = new(AddressFamily.InterNetwork, SocketType.Dgram, ProtocolType.Udp);
            socket.Bind(new IPEndPoint(IPAddress.Loopback, 0));
            return socket;
        }

        /// Sets a private field by name, walking the base types: the socket is
        /// `OpenSimUDPBase`'s and this class declares nothing.
        static void SetField(object target, string name, object value)
        {
            for (Type type = target.GetType(); type is not null; type = type.BaseType)
            {
                FieldInfo field = type.GetField(
                    name, BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.DeclaredOnly);
                if (field is not null)
                {
                    field.SetValue(target, value);
                    return;
                }
            }
            throw new InvalidOperationException(name + " was not found on " + target.GetType().FullName);
        }
    }

    /// The pin's module with its three services already held and, for the two
    /// synthetic cases, the two protected virtual writes answered from here.
    /// `InitModule` (168-192) cannot run in a world like this one: it loads the
    /// connector through `ServerUtils.LoadPlugin` and reaches `MainServer.Instance`,
    /// and `Initialise` (152-166) reads a config section this world has none of.
    /// Setting the fields before the first read is the `SeededPresenceModule` and
    /// `FriendsInServiceTests.ModuleWithService` precedent, and `m_Enabled` is set
    /// because `AddRegion` (202-205) returns without it.
    ///
    /// **The two overrides call the base first and then answer false.** That is
    /// what makes cases 5 and 12 observations and not omissions: the base's two
    /// `Delete`s and the base's one `StoreFriend` still reach the service and are
    /// still in the call log, so the fixture can say that the module discarded a
    /// false answer *and* that the alert fired, where an override that never
    /// called the base would leave the service log empty and the two indistinguishable
    /// from a service that was never asked.
    sealed class SeededFriendsModule : FriendsModule
    {
        readonly bool m_OverrideDelete;
        readonly bool m_OverrideStore;

        public SeededFriendsModule(
            RecordingFriends service, IPresenceService presence, FriendsSimConnector connector, bool overrides)
        {
            m_FriendsService = service;
            m_PresenceService = presence;
            m_FriendsSimConnector = connector;
            m_Enabled = true;
            m_OverrideDelete = overrides;
            m_OverrideStore = overrides;
        }

        /// `DeleteFriendship` (1150-1155) discards both of its `Delete` answers
        /// and returns its own true at 1154, which is why 806's test can only fail
        /// from a subclass and not from the service.
        protected override bool DeleteFriendship(UUID agentID, UUID exfriendID)
        {
            bool answered = base.DeleteFriendship(agentID, exfriendID);
            return m_OverrideDelete ? false : answered;
        }

        /// `StoreRights` (1133-1137) discards `StoreFriend`'s answer and returns
        /// its own true at 1136, the same shape, and 908's test fails the same way.
        protected override bool StoreRights(UUID agentID, UUID friendID, int rights)
        {
            bool answered = base.StoreRights(agentID, friendID, rights);
            return m_OverrideStore ? false : answered;
        }

        /// One cached principal, projected out of `m_Friends` (86) inside the
        /// module, whose value type is a protected nested class and so cannot be
        /// named by a public member here. Sorted by principal so the fixture does
        /// not depend on the dictionary's order.
        public JsonArray CacheRows()
        {
            var rows = new List<(string Principal, int Refcount, FriendInfo[] Friends)>();
            lock (m_Friends)
            {
                foreach (KeyValuePair<UUID, UserFriendData> entry in m_Friends)
                    rows.Add((entry.Key.ToString(), entry.Value.Refcount, entry.Value.Friends));
            }
            rows.Sort((left, right) => string.CompareOrdinal(left.Principal, right.Principal));
            var document = new JsonArray();
            foreach ((string principal, int refcount, FriendInfo[] friends) in rows)
            {
                var list = new JsonArray();
                foreach (FriendInfo info in friends ?? Array.Empty<FriendInfo>())
                {
                    list.Add(new JsonObject
                    {
                        ["principal-id"] = info.PrincipalID.ToString(),
                        ["friend"] = info.Friend,
                        ["my-flags"] = info.MyFlags,
                        ["their-flags"] = info.TheirFlags,
                    });
                }
                document.Add(new JsonObject
                {
                    ["principal"] = principal,
                    ["refcount"] = refcount,
                    ["friends"] = list,
                });
            }
            return document;
        }

        /// `m_OnlineFriendsCache` (88). Its only writer on this path is
        /// `CacheFriendOnline` (310-321), reached from `LocalStatusNotification`
        /// (1062) -- which needs the *asker* to be a presence, and it is not. So
        /// this is empty in every case, and it is recorded anyway because a port
        /// that filled it on a door would otherwise look the same as one that did
        /// not. The sets are unordered, so each row is sorted.
        public JsonArray OnlineRows()
        {
            var rows = new List<(string Principal, List<string> Friends)>();
            lock (m_OnlineFriendsCache)
            {
                foreach (KeyValuePair<UUID, HashSet<UUID>> entry in m_OnlineFriendsCache)
                {
                    var friends = entry.Value.ToList();
                    friends.Sort();
                    rows.Add((entry.Key.ToString(), friends.Select(id => id.ToString()).ToList()));
                }
            }
            rows.Sort((left, right) => string.CompareOrdinal(left.Principal, right.Principal));
            var document = new JsonArray();
            foreach ((string principal, List<string> friends) in rows)
            {
                var list = new JsonArray();
                foreach (string friend in friends)
                    list.Add(friend);
                document.Add(new JsonObject { ["principal"] = principal, ["friends"] = list });
            }
            return document;
        }

        /// The two book-keeping sets (94, 100) and the scene list (73).
        /// `OnClientLogin` (429-445) fills the first two for the friend when it is
        /// seated, and `OnMakeRootAgent` (335-350) removes from the first; neither
        /// door is reached from a login here. `scenes` is 1 wherever the module was
        /// added and 0 in the two null-handler rows, which is what witnesses that
        /// arrangement without a label.
        public JsonObject Flags()
        {
            var notify = new JsonArray();
            var list = new JsonArray();
            lock (m_NeedsToNotifyStatus)
            {
                foreach (UUID id in m_NeedsToNotifyStatus.OrderBy(id => id.ToString()))
                    notify.Add(id.ToString());
            }
            lock (m_NeedsListOfOnlineFriends)
            {
                foreach (UUID id in m_NeedsListOfOnlineFriends.OrderBy(id => id.ToString()))
                    list.Add(id.ToString());
            }
            return new JsonObject
            {
                ["scenes"] = m_Scenes.Count,
                ["needs-to-notify-status"] = notify,
                ["needs-list-of-online-friends"] = list,
            };
        }
    }

    /// One call the module made on the friends service, with the answer it got and
    /// the exception it threw, if either, and **the rows the store held**.
    ///
    /// `IFriendsService` has five members (IFriendsService.cs 82-89) and the
    /// module reaches four of them: both `GetFriends` spellings are possible,
    /// `StoreFriend` comes from `StoreRights`/`StoreBackwards`/`StoreFriendships`
    /// (1133-1148) and both `Delete` spellings from `DeleteFriendship`
    /// (1150-1155). The overload a call arrived through is recorded, because the
    /// two `GetFriends` and the two `Delete` are different members of the
    /// interface and a port that called the wrong one is a different region. Both
    /// doors go through the `UUID` spellings: 1113 and 1152-1153.
    ///
    /// `GetFriends` answers from the one store and recomputes both flags arms on
    /// every call. `MyFlags` is the row's own; `TheirFlags` is the **reciprocal**
    /// row's flags, or -1 when there is no reciprocal row -- the
    /// `case when b.Flags is null then -1 else b.Flags end` arm of the reciprocal
    /// left self-join at SQLiteFriendsData.cs 49. Both doors seed a reciprocal, so
    /// -1 is unreachable here and a row that answers it would be a finding.
    ///
    /// `Refuse` answers false and changes nothing, as a store that refused does.
    /// Both write helpers discard the answer -- 1136 and 1154 -- so the refusal
    /// shows in `rows` and in the call log and in nothing else the module does,
    /// which is the whole of what cases 4 and 11 witness.
    sealed class RecordingFriends : IFriendsService
    {
        /// One row of the store. Both ids are text because the pin's
        /// `FriendsData.Friend` is text and the pair is what the join matches on.
        readonly record struct Row(string Principal, string Friend, int Flags);

        /// The store, in write order. A repeated pair replaces, as the
        /// `replace into` at 276 does: the old row goes and the new one is
        /// appended.
        readonly List<Row> store = new();

        public readonly List<JsonObject> CallsList = new();
        public bool Refuse;

        /// **The call log only.** The rows are the store's state and survive the
        /// clear, which is what lets a refused delete leave rows for the following
        /// `RecacheFriends` (810, 1020) to read back and reinstall.
        public void Reset() => CallsList.Clear();

        /// A row the arrangement put in the store before the world was built. It
        /// records no call, because no call was made.
        public void Seed(UUID principal, UUID friend, int flags) =>
            store.Add(new Row(principal.ToString(), friend.ToString(), flags));

        /// The calls in the order the module made them, each with the answer the
        /// stub gave.
        public JsonArray Calls()
        {
            var calls = new JsonArray();
            foreach (JsonObject call in CallsList)
                calls.Add(call.DeepClone());
            return calls;
        }

        /// The store's rows after the case, sorted by principal then friend. This
        /// is what `rows` carries and it is the pin's state and not the module's:
        /// a refused delete leaves both rows in it while `cache` empties, and a
        /// successful one empties it while `cache` refills from it.
        public JsonArray Rows()
        {
            List<Row> sorted = new(store);
            sorted.Sort((left, right) =>
            {
                int byPrincipal = string.CompareOrdinal(left.Principal, right.Principal);
                return byPrincipal != 0 ? byPrincipal : string.CompareOrdinal(left.Friend, right.Friend);
            });
            var rows = new JsonArray();
            foreach (Row row in sorted)
            {
                rows.Add(new JsonObject
                {
                    ["principal"] = row.Principal,
                    ["friend"] = row.Friend,
                    ["flags"] = row.Flags,
                });
            }
            return rows;
        }

        public FriendInfo[] GetFriends(UUID principalID) =>
            Answer("GetFriends(UUID)", principalID.ToString());

        public FriendInfo[] GetFriends(string principalID) =>
            Answer("GetFriends(string)", principalID);

        public bool StoreFriend(string principalID, string friend, int flags) =>
            Write("StoreFriend", principalID, friend, flags);

        public bool Delete(UUID principalID, string friend) =>
            Write("Delete(UUID)", principalID.ToString(), friend, 0);

        public bool Delete(string principalID, string friend) =>
            Write("Delete(string)", principalID, friend, 0);

        FriendInfo[] Answer(string method, string principal)
        {
            JsonObject call = Call(method, principal, null, 0);
            FriendInfo[] rows = Read(principal);
            var answered = new JsonArray();
            foreach (FriendInfo info in rows)
            {
                answered.Add(new JsonObject
                {
                    ["principal-id"] = info.PrincipalID.ToString(),
                    ["friend"] = info.Friend,
                    ["my-flags"] = info.MyFlags,
                    ["their-flags"] = info.TheirFlags,
                });
            }
            call["answer"] = answered;
            return rows;
        }

        /// The store's answer for one principal: every row whose principal is
        /// this one, each carrying its own flags and the reciprocal row's flags or
        /// -1. The join is SQLiteFriendsData.cs 49's, written out rather than
        /// executed -- `a.PrincipalID = b.Friend and a.Friend = b.PrincipalID` --
        /// because a left join with no reciprocal row is the -1 arm and not a
        /// missing row.
        FriendInfo[] Read(string principal)
        {
            var answered = new List<FriendInfo>();
            foreach (Row row in store)
            {
                if (!Same(row.Principal, principal))
                    continue;
                // 63-83 skips a principal that is not a universal user
                // identifier; 43-61 would throw. Skipping is the safe reading of
                // an unreachable input and is what this harness can do.
                if (!Util.ParseUniversalUserIdentifier(row.Principal, out UUID id))
                    continue;
                int reciprocal = -1;
                foreach (Row other in store)
                {
                    if (Same(other.Principal, row.Friend) && Same(other.Friend, row.Principal))
                    {
                        reciprocal = other.Flags;
                        break;
                    }
                }
                answered.Add(new FriendInfo
                {
                    PrincipalID = id,
                    Friend = row.Friend,
                    MyFlags = row.Flags,
                    TheirFlags = reciprocal,
                });
            }
            return answered.ToArray();
        }

        bool Write(string method, string principal, string friend, int flags)
        {
            JsonObject call = Call(method, principal, friend, flags);
            if (Refuse)
            {
                call["answer"] = false;
                return false;
            }
            // A repeated pair replaces, as the `replace into` at 276 does: the old
            // row goes and the new one is appended. `SQLiteFriendsData.Delete`
            // (61-73) returns true unconditionally at 72 whether or not a row
            // went, so a delete's answer is true on every path that reaches it.
            store.RemoveAll(row => Same(row.Principal, principal) && Same(row.Friend, friend));
            if (method == "StoreFriend")
                store.Add(new Row(principal, friend, flags));
            call["answer"] = true;
            return true;
        }

        static bool Same(string left, string right) =>
            string.Equals(left, right, StringComparison.Ordinal);

        JsonObject Call(string method, string principal, string friend, int flags)
        {
            var call = new JsonObject { ["method"] = method, ["principal"] = principal };
            if (friend is not null)
                call["friend"] = friend;
            if (method == "StoreFriend")
                call["flags"] = flags;
            CallsList.Add(call);
            return call;
        }
    }

    /// The six members of the pin's `IPresenceService` (IPresenceService.cs
    /// 59-105). Only `GetAgents` is reached by this row, by 822 and 929 and by
    /// `StatusNotify`'s 646 during the arrival, and it answers empty in every
    /// case: the friend is either here, as a child here, or absent, and the
    /// harness has no second region to place them on. `NullPresenceData.Instance`,
    /// which the scene's own connector answers from, is one store for the whole
    /// process (SceneHelpers.cs 311-316) and every case logs the same ids in, so
    /// the real connector's answer would grow with the case number.
    sealed class StubPresence : IPresenceService
    {
        public readonly List<string[]> CallsList = new();

        public void Reset() => CallsList.Clear();

        public bool LoginAgent(string userID, UUID sessionID, UUID secureSessionID) => true;

        public bool LogoutAgent(UUID sessionID) => true;

        public bool LogoutRegionAgents(UUID regionID) => true;

        public bool ReportAgent(UUID sessionID, UUID regionID) => true;

        public PresenceInfo GetAgent(UUID sessionID) => null;

        public PresenceInfo[] GetAgents(string[] userIDs)
        {
            CallsList.Add(userIDs);
            return Array.Empty<PresenceInfo>();
        }

        /// The agent ids each `GetAgents` asked for, in order. The module asks
        /// once per door at 822 and 929 when the local leg did not answer, and
        /// once per arrival through `StatusNotify` (646); the question is whether
        /// it asked at all.
        public JsonArray Calls()
        {
            var calls = new JsonArray();
            foreach (string[] call in CallsList)
            {
                var ids = new JsonArray();
                foreach (string id in call)
                    ids.Add(id);
                calls.Add(ids);
            }
            return calls;
        }
    }

    /// The pin's own connector with the one virtual method recorded, which neither
    /// door calls. `FriendshipTerminated` (99-110) and `GrantRights` (112-125) are
    /// **not** virtual, and neither is `StatusNotify` (127-139); all four funnel
    /// into the private `Call` (141-185), which `Util.FireAndForget`s a POST to the
    /// other region's `/friends` and returns true at 184 on every path. A
    /// recording subclass therefore cannot witness them, and this row does not
    /// claim to: `env.connector` says so once and every case's `connector` is the
    /// empty list that says it per case. `presence-service` is the witness for
    /// whether the leg was reached at all.
    sealed class RecordingConnector : FriendsSimConnector
    {
        public readonly List<JsonObject> CallsList = new();

        public void Reset() => CallsList.Clear();

        public override bool FriendshipOffered(
            GridRegion region, UUID userID, UUID friendID, string message, string userName)
        {
            CallsList.Add(new JsonObject
            {
                ["method"] = "FriendshipOffered",
                // The region the pin was handed, or null when it found none:
                // 719-721 asks for one and calls only when it has it.
                ["region"] = region is null ? null : region.ServerURI,
                ["from"] = userID.ToString(),
                ["to"] = friendID.ToString(),
                ["message"] = message,
                ["from-name"] = userName,
                ["answer"] = true,
            });
            return true;
        }

        public JsonArray Calls()
        {
            var calls = new JsonArray();
            foreach (JsonObject call in CallsList)
                calls.Add(call.DeepClone());
            return calls;
        }
    }

    #endregion
}