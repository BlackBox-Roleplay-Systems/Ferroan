// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Q905 (row P5.108): what the pinned region posts for the four writes a viewer's
// packet asks for, and what the viewer gets — the alert text and its `modal` flag,
// the picks reply, or nothing at all.
//
// The four handlers are the pin's own: `UserProfileModule.NotesUpdate`
// (UserProfileModule.cs 1438-1470), `ClassifiedDelete` (828-860), `PickDelete`
// (1352-1383) and `UpdateUserPreferences` (1487-1507). Each is called here the way
// the viewer's packet reaches it in a region, over a real `Scene`, a real presence
// graph and a real `LLClientView`, so the packets recorded are the ones the pin
// builds and not a reading of them. The seam is the last call the send path makes:
// `LLUDPServer.SendPacket` (LLUDPServer.cs 687) is `virtual`, and the override keeps
// the packet instead of writing it to a socket — the one seam `tools/dwell-oracle`
// and Q885's `botprofile` mode both use.
//
// What the module posts is recorded off the wire, not off the module. Two loopback
// `BaseHttpServer`s stand in for the grid's two profile endpoints — the region's own
// `[UserProfiles] ProfileServiceURL`, which the local branch of
// `GetUserProfileServerURI` (1918-1934) answers with, and a visitor's home
// `ProfileServerURI` server URL, which the foreign branch answers with through
// `UserManagementModule.GetUserServerURL` (893-959) — and each carries the four
// method names the pin's own connectors register (`UserProfilesConnector.cs` 91-101
// and `LocalUserProfilesServiceConnector.cs` 137-147). The endpoint is the pin's
// server and not a socket this file speaks HTTP to, which is the point: 639-701
// answers `POST /` from the request's content type and returns at 701 before 704's
// stream-handler lookup, so the only route to a handler at the root is the JSON-RPC
// table 666 dispatches on, and a post recorded here is one the region sent with the
// `application/json-rpc` 659-661 asks for. The client is the one
// `BaseOpenSimServer.cs` 105 builds, with a null proxy, and `http_clients` records
// it. The ports are chosen at run time and so are not recorded; the endpoint is
// recorded by name. `header_names` records the four names `OSHttpRequest.Headers`
// (85) carries on every post: `WebUtil.cs` 640-647 sets a `Connection` on each one
// and the handler has no way to read it back, so the fixture records the post as the
// handler saw it and not as the client built it.
//
// The locality of the viewer is the pin's own, not a stub's. `m_userManagementModule`
// is a real `UserManagementModule` whose scene list, user cache and null account
// service are the fields a loaded module holds, and whose cache holds a `UserAccount`
// seeded through the public `AddUser` (1084-1101). That is what `IsLocalGridUser`
// (1312-1335) and `GetUserServerURL` read, so the three states the row names — a
// resident of this region, a visitor with a home profile address, and a visitor
// without one — are three cache rows and not three branches written here.
//
// The module is put into the state the four writes need by the pin's own
// `RegionLoaded` (363-380) and not by a write to the private field 370 assigns. That
// needs the two fields of the uninitialised scene its constructor would have set:
// `m_eventManager`, which 378-379 subscribes on, and `ModuleInterfaces`
// (SceneBase.cs 79), the table `RequestModuleInterface<T>` (493-499) answers from.
// The table holds `IUserManagement` and nothing else, so 368's `IGroupsModule`
// answers null and 370's does not; 371-376's "UserManagementModule not loaded.
// Profiles Disabled" is a state this recording does not reach, and
// `docs/found/Q861.md` 15 proposes it as its own item. `module_state` records what
// every build was held to and a build that is not in the loaded state throws.
//
// `Enabled` and `ProfileServerUri` are set to the values `Initialise` (275-315)
// leaves rather than by calling it: its last act before `Enabled = true` is
// `MainConsole.Instance.Commands.AddCommand` (310-313), and `MainConsole.Instance`
// is a static field no host has set here (MainConsole.cs 32, 34-38), so calling it
// would throw at 301 and leave `Enabled` false, which 365-366 would then return on.
// The one part of `Initialise` the fixture does witness is the canonicalisation at
// 297-304, recorded under `uri_form` for a fixed sample; the URL this run stores is
// that canonical form of its own stub.
//
// The replies are inputs, and every one of them is a row of
// `fixtures/profiles/service.json`, which records the pinned service answering the
// same method, or is derived from a pinned handler and cited as such under
// `reply_source`. None is written as text: the stubs answer from the method table, so
// a recorded reply is the string the pin's own `JsonRpcResponse.Serialize`
// (JsonRpcResponse.cs 126-145) writes and `BaseHttpServer.cs` 1492-1494 sends, and
// its `id` is the one the posted body carried, echoed at 1447-1448. The pinned
// `JsonRpcRequest` reads no member of a reply but `_Result`, `error` and `result`
// (JsonRpcRequestManager.cs 99-118 and 167-183), and neither handler reads the object
// the deserialised `result` was written back into, so an id reaches no branch.
//
// The two `JsonRpcRequest` overloads do not agree on what success is, and that is
// the difference the recording is most useful for. `classified_delete` and
// `picks_delete` bind the `ref OSD` overload (142-184), which needs `_Result` and no
// `error` and never reads `result`; `avatar_notes_update` and
// `user_preferences_update` bind the `ref object` overload (65-122), which also
// needs a `result` map. The `no-result` reply is the shape `service.json` recorded
// for `picks_delete` — its one row with neither a `result` nor an `error` — and the
// shape `UserProfilesHandlers.cs` 148 and 279 leave by returning `true` without
// setting one; the fixture's own `classified_delete` row is a refusal, so a
// successful classified delete answers with this shape too. It is a success for one
// pair of handlers and a failure for the other, and every scenario answered with it
// says in `reply_note` which of the two overloads it turns on, or that no post is
// made and the reply is not reached.
//
// The posted `id` is `UUID.Random().ToString()` at 844, 1362, 1464 and 1501, so
// every recorded body and reply has its 36 characters replaced by `id_placeholder`
// and `id_masked` says whether the replacement matched exactly once in each. The
// placeholder is the same length, and `content_length` is the length the request
// carried (WebUtil.cs 634 sets it from the serialised body), so neither length is
// counted off the text this file re-serialises. Pick names are distinct because
// `SendAvatarPicksReply` (LLClientView.cs 4374-4409) sorts a copy of the dictionary
// with `List.Sort`, which is not stable.

using System.Collections.Specialized;
using System.Globalization;
using System.Net;
using System.Net.Sockets;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using OpenMetaverse;
using OpenMetaverse.Packets;
using OpenMetaverse.StructuredData;
using OpenSim.Framework;
using OpenSim.Framework.Servers.HttpServer;
using OpenSim.Region.ClientStack.LindenUDP;
using OpenSim.Region.CoreModules.Avatar.UserProfiles;
using OpenSim.Region.CoreModules.Framework.UserManagement;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Services.Interfaces;

/// <summary>
/// The pinned region's four profile writes, measured at Pin10
/// <c>7dbaf74dd6</c>: what it posts, to which of the grid's two endpoints, and what
/// its viewer is told.
/// </summary>
static class WritesCases
{
    /// <summary>The pin this file measures, recorded in the fixture's header.</summary>
    const string Pin = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

    /// <summary>
    /// The 36 characters every posted `id` is replaced with. The same length as the
    /// UUID it stands for, so a masked body is as long as the one posted.
    /// </summary>
    const string IdPlaceholder = "00000000-0000-0000-0000-000000000000";

    /// <summary>The `"id"` member of a posted body, and nothing else: `"UserId"` and
    /// `"TargetId"` carry UUIDs too and are not masked.</summary>
    static readonly Regex IdMember = new("\"id\"\\s*:\\s*\"[0-9a-fA-F-]{36}\"", RegexOptions.Compiled);

    /// <summary>A recorded body or reply past this is cut and its true length recorded
    /// beside it, as `RedirectCases` cuts the texts its hops carry. The region posts a
    /// few hundred bytes and the service answers with a few hundred more, so a longer
    /// text is not one the four handlers produce.</summary>
    const int MaxText = 8192;

    /// <summary>A request carrying more header names than this is cut and its cut
    /// recorded, as `MaxText` cuts a text. `WebUtil` 616-649 sets six of them, so a
    /// longer list is not one the four writes produce.</summary>
    const int MaxHeaderNames = 32;

    /// <summary>The sample `Initialise` (297-304) canonicalises, for `uri_form`. An
    /// IP literal, so the check needs no resolver.</summary>
    const string UriSample = "http://127.0.0.1:12345/";

    static readonly UUID Viewer = UUID.Parse("00000000-0000-0000-0000-0000000000aa");

    /// <summary>The resident a note is about: present in the graph in two scenarios
    /// and not an NPC in either.</summary>
    static readonly UUID Subject = UUID.Parse("00000000-0000-0000-0000-0000000000bb");

    /// <summary>The local root NPC a note is refused about.</summary>
    static readonly UUID Npc = UUID.Parse("00000000-0000-0000-0000-0000000000cc");

    /// <summary>The three cached picks. Their names are distinct because the picks
    /// reply sorts a copy of the dictionary with an unstable sort.</summary>
    static readonly UUID PickA = UUID.Parse("00000000-0000-0000-0000-0000000000d1");
    static readonly UUID PickB = UUID.Parse("00000000-0000-0000-0000-0000000000d2");
    static readonly UUID PickC = UUID.Parse("00000000-0000-0000-0000-0000000000d3");
    const string PickAName = "Alpha pick";
    const string PickBName = "Beta pick";
    const string PickCName = "Gamma pick";

    /// <summary>A pick id the cached list does not hold, so `PickDelete` 1374-1375
    /// removes nothing and 1380 answers with the list it found. Its own id and not a
    /// classified's, so a reader cannot take the scenario for one about the two kinds
    /// being confused.</summary>
    static readonly UUID PickAbsent = UUID.Parse("00000000-0000-0000-0000-0000000000d4");

    /// <summary>The two cached classifieds.</summary>
    static readonly UUID ClassA = UUID.Parse("00000000-0000-0000-0000-0000000000e1");
    static readonly UUID ClassB = UUID.Parse("00000000-0000-0000-0000-0000000000e2");
    const string ClassAName = "A shop";
    const string ClassBName = "B stall";

    const string Note = "a note about a resident";

    /// <summary>The id `NotesUpdate`'s guard at 1442-1443 returns before it looks at
    /// anything else, taken from the pin's own constant at `Constants.cs` 85 rather
    /// than re-parsed from the string at 84.</summary>
    static readonly UUID MrOpenSim = Constants.m_MrOpenSimID;

    // The five replies the two stubs answer with, each carrying the row it was taken
    // from. None is written as text: the stubs answer from the method table
    // `BaseHttpServer` dispatches on, so a recorded reply is the string the pin's own
    // `JsonRpcResponse.Serialize` (JsonRpcResponse.cs 126-145) writes and the server
    // puts on the wire at BaseHttpServer.cs 1492-1494.

    static readonly string ServiceRows = "fixtures/profiles/service.json";

    /// <summary>One reply a stub answers with: the `result` members it echoes, or the
    /// error it refuses with, or neither, and the value the service-side handler
    /// returns.</summary>
    sealed class ServiceReply
    {
        public required string Name { get; init; }

        public required string Source { get; init; }

        /// <summary>The `result` members, built from the posted `params`, or null when
        /// the service-side handler sets no `Result` and
        /// `JsonRpcResponse.Serialize` (128-129) therefore writes no `result`.</summary>
        public Func<OSDMap, OSDMap> Result { get; init; }

        /// <summary>`ErrorCode.InternalError` (JsonRpcResponse.cs 39), or 0:
        /// `JsonRpcError.Code` reads 0 as no error at all (47-55), and `Serialize`
        /// writes `error` only when it is not 0 (131-134).</summary>
        public int Code { get; init; }

        public string Message { get; init; }

        /// <summary>What the service-side handler returns, which is the value
        /// `BaseHttpServer.cs` 1462 tests.</summary>
        public bool Accepted { get; init; }
    }

    /// <summary>`service.json`, the `avatar_notes_update` row: the service writes back
    /// the three members it was given, which `UserProfilesHandlers.cs` 334-338 does
    /// through `OSD.SerializeMembers` of the note it filled. The row recorded for an
    /// empty note carries no `Notes`; no scenario here posts one.</summary>
    static readonly ServiceReply NoteAccepted = new()
    {
        Name = "note-accepted",
        Source = ServiceRows + ", the avatar_notes_update row",
        Result = posted => new OSDMap
        {
            ["UserId"] = posted["UserId"],
            ["TargetId"] = posted["TargetId"],
            ["Notes"] = posted["Notes"],
        },
        Accepted = true,
    };

    /// <summary>`service.json`, the `user_preferences_update email` row: the result
    /// carries `UserId`, `Visible` and `EMail` and not the `IMViaEmail` the params
    /// carried, which `UserProfilesHandlers.cs` 474-478 does through
    /// `OSD.SerializeMembers` of the `UserPreferences` the service filled at 471-473.
    /// The stub echoes the members the post carried, so the recorded results carry two
    /// and not three: `UserProfileModule.cs` 1489-1494 builds the preferences with
    /// `UserId`, `IMViaEmail` and `Visible` and no email, and a member the post does not
    /// carry is dropped the way `service.json`'s own `avatar_notes_update clear` row
    /// drops an empty `Notes`.</summary>
    static readonly ServiceReply PreferencesAccepted = new()
    {
        Name = "preferences-accepted",
        Source = ServiceRows + ", the user_preferences_update email row",
        Result = posted => new OSDMap
        {
            ["UserId"] = posted["UserId"],
            ["Visible"] = posted["Visible"],
            ["EMail"] = posted["EMail"],
        },
        Accepted = true,
    };

    /// <summary>`service.json`, the `user_preferences_update` row: the service had no
    /// `UserAccountService` of the type it needed, which
    /// `UserProfilesHandlers.cs` 480-483 answers with.</summary>
    static readonly ServiceReply SettingsRefused = new()
    {
        Name = "settings-refused",
        Source = ServiceRows + ", the user_preferences_update row",
        Code = ErrorCode.InternalError,
        Message = "UserAccountService settings error in UserProfileService!",
        Accepted = false,
    };

    /// <summary>`service.json`, the `classified_delete` row: the data layer refused the
    /// row, which `UserProfilesHandlers.cs` 150-152 and 281-283 answer with — the one
    /// text both deletes share.</summary>
    static readonly ServiceReply DataRefused = new()
    {
        Name = "data-refused",
        Source = ServiceRows + ", the classified_delete row — the one text "
            + "UserProfilesHandlers.cs 150-152 and 281-283 share",
        Code = ErrorCode.InternalError,
        Message = "data error removing record",
        Accepted = false,
    };

    /// <summary>`service.json`, the `picks_delete` row: the one row in it with neither a
    /// `result` nor an `error`, which is what `UserProfilesHandlers.cs` 148 and 279 leave
    /// by returning `true` without setting `Result`, so the reply carries `id` and
    /// `jsonrpc` and nothing else. The fixture's own `classified_delete` row is the
    /// refusal `DataRefused` carries, so a successful classified delete answers with this
    /// shape too. It is the reply that tells the two `JsonRpcRequest` overloads apart:
    /// `CanonicalizeResults` (WebUtil.cs 706-743) leaves `_Result` the parsed map, which
    /// the `ref OSD` overload accepts (JsonRpcRequestManager.cs 167-183) and the
    /// `ref object` overload refuses for want of a `result` member (113-118).</summary>
    static readonly ServiceReply NoResult = new()
    {
        Name = "no-result",
        Source = ServiceRows + ", the picks_delete row — its one row with neither a result "
            + "nor an error, and the shape UserProfilesHandlers.cs 148 and 279 leave by "
            + "returning true without setting one",
        Accepted = true,
    };

    /// <summary>The scenarios, in the order the fixture records them.</summary>
    public static int Run()
    {
        // The region installs en-US (`ProcessSetupService.cs` 31-35), and
        // `SendAvatarPicksReply` sorts with the current culture's `string.Compare`.
        CultureInfo.CurrentCulture = new CultureInfo("en-US");
        CultureInfo.CurrentUICulture = new CultureInfo("en-US");

        uint localPort = FreePort();
        uint homePort = FreePort();
        var answer = new Answer();
        var local = new Recorder("local", answer);
        var home = new Recorder("home", answer);

        // The pin's own start-up call, with the two certificate flags and the null
        // proxy `BaseOpenSimServer.cs` 105 passes and the defaults 72-73 give it.
        // `WebUtil`'s static constructor (70-73) has already run it once with the
        // strict flags and `HttpClient.DefaultProxy`, and 266-273 is what turns a null
        // proxy into `UseProxy = false` on the handler `GetNewGlobalHttpClient` (283-285)
        // hands every post, taken at 601. `RedirectCases.cs` 115 makes the same call.
        WebUtil.SetupHTTPClients(true, true, null, 0);
        SocketsHttpHandler clients = WebUtil.SharedSocketsHttpHandler;
        if (clients is null || clients.UseProxy || clients.MaxConnectionsPerServer != 32)
        {
            throw new InvalidOperationException(
                "the shared handler is not the one WebUtil.cs 211-273 builds for a null proxy");
        }

        var localServer = new Stub(localPort, local);
        local.Register(localServer);
        localServer.Start(false, false);
        var homeServer = new Stub(homePort, home);
        home.Register(homeServer);
        homeServer.Start(false, false);

        string localUrl = "http://127.0.0.1:" + localPort + "/";
        string homeUrl = "http://127.0.0.1:" + homePort + "/";

        // What `Initialise` (297-304) does to the URL before it stores it, including
        // the check that makes it throw rather than store an unresolvable host. The
        // stub is an IP literal, so this needs no resolver and cannot fail here; an
        // assertion beside it says so rather than assuming.
        var localUri = new OSHTTPURI(localUrl, true);
        if (!localUri.IsValidHost || !localUri.IsResolvedHost)
        {
            throw new InvalidOperationException("the local stub URL did not pass the Initialise check");
        }

        try
        {
            // The state every scenario's build is held to, measured on a build of the
            // same shape taken before any of them runs. `Build` enforces the same
            // read-backs on all twenty-seven and throws if one fails, so this is the
            // record of what they were held to and not a twenty-eighth scenario.
            List<Scenario> specs = Scenarios();
            Rig stateRig = Build(specs[0], local, home, localUri.URI, homeUrl);
            JsonObject moduleState = stateRig.State;
            stateRig.Dispose();

            var scenarios = new JsonArray();
            foreach (Scenario spec in specs)
            {
                answer.Shape = spec.Reply;
                scenarios.Add(Observe(spec, local, home, localUri.URI, homeUrl));
            }

            Console.WriteLine(new JsonObject
            {
                ["pin"] = Pin,
                ["culture"] = "en-US",
                ["runtime"] = RuntimeInformation.FrameworkDescription,
                ["handlers"] = new JsonArray
                {
                    "UserProfileModule.NotesUpdate (UserProfileModule.cs 1438-1470)",
                    "UserProfileModule.ClassifiedDelete (UserProfileModule.cs 828-860)",
                    "UserProfileModule.PickDelete (UserProfileModule.cs 1352-1383)",
                    "UserProfileModule.UpdateUserPreferences (UserProfileModule.cs 1487-1507)",
                },
                ["module_state"] = moduleState,
                ["endpoint_resolution"] = "UserProfileModule.GetUserProfileServerURI (UserProfileModule.cs 1918-1934)",
                ["locality"] = new JsonArray
                {
                    "UserManagementModule.IsLocalGridUser (UserManagementModule.cs 1312-1335)",
                    "UserManagementModule.GetUserServerURL (UserManagementModule.cs 893-959)",
                    "UserManagementModule.AddUser (UserManagementModule.cs 1084-1101)",
                },
                ["find_presence"] = "UserProfileModule.cs 1957-1964 (GetScenePresence, then !IsChildAgent)",
                ["senders"] = new JsonArray
                {
                    "LLClientView.SendAgentAlertMessage (LLClientView.cs 3232-3244)",
                    "LLClientView.SendAvatarPicksReply (LLClientView.cs 4374-4409)",
                },
                ["rpc_overloads"] = new JsonObject
                {
                    ["ref_osd"] = "JsonRpcRequestManager.cs 142-184: _Result must be a map and carry no error; result is not read",
                    ["ref_object"] = "JsonRpcRequestManager.cs 65-122: the same, and result must also be present and a map",
                    ["bound_to_ref_osd"] = new JsonArray { "classified_delete", "picks_delete" },
                    ["bound_to_ref_object"] = new JsonArray { "avatar_notes_update", "user_preferences_update" },
                },
                ["http_clients"] = new JsonObject
                {
                    ["built_by"] = "WebUtil.SetupHTTPClients(true, true, null, 0), the call "
                        + "BaseOpenSimServer.cs 105 makes with the two defaults 72-73",
                    ["used_by"] = "WebUtil.GetNewGlobalHttpClient(timeout), WebUtil.cs 283-285, taken at 601",
                    ["allow_auto_redirect"] = clients.AllowAutoRedirect,
                    ["max_automatic_redirects"] = clients.MaxAutomaticRedirections,
                    ["use_proxy"] = clients.UseProxy,
                    ["max_connections_per_server"] = clients.MaxConnectionsPerServer,
                    ["automatic_decompression"] = clients.AutomaticDecompression.ToString(),
                    ["connect_timeout_seconds"] = (int)clients.ConnectTimeout.TotalSeconds,
                    ["connection_limit_source"] = "WebUtil.cs 219 falls back to s_connectionLimit (63) "
                        + "because the 0 BaseOpenSimServer.cs 105 passes is not greater than 0",
                },
                ["request_headers"] = new JsonObject
                {
                    ["content_type"] = "WebUtil.cs 632-633 sets it from the rpc flag, and "
                        + "BaseHttpServer.cs 659-668 switches on it: `application/json-rpc` is the "
                        + "only value that reaches the JSON-RPC table at 1426-1495, so a post "
                        + "recorded here arrived with that value",
                    ["header_names"] = "the names `OSHttpRequest.Headers` (85) carries on each post, "
                        + "sorted: `content-type` and `opensim-request-id`, which `WebUtil.cs` 632-633 "
                        + "and 649 set, and `remote_addr` and `remote_port`, which the listener carries. "
                        + "`content-length` is read off `OSHttpRequest.ContentLength` (60-64) and not off "
                        + "the collection, and `Connection` — which `WebUtil.cs` 640-647 sets on every post "
                        + "— is in neither the collection nor a property any of the four handlers reads, so "
                        + "nothing the client put on the wire for it is observable from here",
                    ["request_id"] = "WebUtil.cs 649 sends `opensim-request-id`, numbered by RequestNumber (107)",
                },
                ["uri_form"] = UriForm(),
                ["id_placeholder"] = IdPlaceholder,
                ["id_mask"] = "the posted `id` is UUID.Random().ToString() at UserProfileModule.cs 844, 1362, 1464 and 1501; "
                    + "every recorded body has its 36 characters replaced by id_placeholder, which is the same length, "
                    + "so body_len is the length posted and id_masked says the replacement matched exactly once",
                ["service_rows"] = ServiceRows,
                ["scenarios"] = scenarios,
            }.ToJsonString(new JsonSerializerOptions { WriteIndented = true }));

            return 0;
        }
        finally
        {
            homeServer.Stop(true);
            localServer.Stop(true);
        }
    }

    /// <summary>What `Initialise` (297-304) does to a profile service URL before it
    /// stores it, and what `GetUserServerURL` (912-919) does to a visitor's.</summary>
    static JsonObject UriForm()
    {
        var uri = new OSHTTPURI(UriSample, true);
        var host = new OSHHTPHost(UriSample);
        return new JsonObject
        {
            ["sample"] = UriSample,
            ["oshttpuri"] = new JsonObject
            {
                ["is_valid_host"] = uri.IsValidHost,
                ["is_resolved_host"] = uri.IsResolvedHost,
                ["uri"] = uri.URI,
            },
            ["oshhtphost"] = new JsonObject
            {
                ["is_valid_host"] = host.IsValidHost,
                ["uri"] = host.URI,
            },
        };
    }

    /// <summary>Who the viewer is, which is the branch `GetUserProfileServerURI` takes.</summary>
    enum Actor
    {
        /// <summary>A resident of this region: the cache row says local, so the
        /// module's own `ProfileServerUri` answers.</summary>
        Local,

        /// <summary>A visitor whose `ProfileServerURI` server URL is set, so the home
        /// endpoint answers and `ClassifiedDelete` refuses instead of posting.</summary>
        Home,

        /// <summary>A visitor with no server URLs and an empty home URL, so
        /// `GetUserServerURL` answers empty and all four handlers return in silence.</summary>
        NoHome,
    }

    /// <summary>What the presence graph holds for the id a note is about.</summary>
    enum Kind
    {
        /// <summary>A root NPC: found by the graph, and an NPC, so the note is refused.</summary>
        NpcRoot,

        /// <summary>A child NPC: in the graph and refused by `!p.IsChildAgent`, so the
        /// note proceeds.</summary>
        NpcChild,

        /// <summary>A presence that is not an NPC: found, and the note proceeds.</summary>
        User,

        /// <summary>No presence at all: `GetScenePresence` answers null.</summary>
        Absent,
    }

    /// <summary>One scenario: the actor, the presence, what is in the profile cache
    /// before the call, the reply the stub gives, and the call itself.</summary>
    sealed class Scenario
    {
        public required string Name { get; init; }

        /// <summary>What the scenario asks for, in the words of the handler.</summary>
        public required string CallDescription { get; init; }

        public required Actor Actor { get; init; }

        public required Kind Presence { get; init; }

        /// <summary>The id the presence graph holds the presence under, ignored when
        /// <see cref="Presence"/> is <see cref="Kind.Absent"/>.</summary>
        public UUID PresenceId { get; init; }

        public bool SeedPicks { get; init; }

        public bool SeedClassifieds { get; init; }

        public required ServiceReply Reply { get; init; }

        /// <summary>What this scenario turns the reply's shape on, when that is not the
        /// shape's own point. The citation the reply came from travels with the shape.</summary>
        public string ReplyNote { get; init; }

        /// <summary>The posts the scenario expects, and the endpoint they must go to.
        /// A scenario whose actor degraded would otherwise record a plausible silence
        /// where a post belonged.</summary>
        public required int Posts { get; init; }

        public string Endpoint { get; init; } = "";

        public required Action<Rig> Call { get; init; }
    }

    /// <summary>
    /// The twenty-seven scenarios. The row names six behaviours — success, a refusal
    /// by the service, a visitor with a home profile address, a visitor without one, a
    /// note about a local root NPC, and the classified delete's effect on cached
    /// picks — and each of the four handlers gets its share, with the controls that
    /// tell those behaviours apart from the ones beside them.
    /// </summary>
    static List<Scenario> Scenarios() =>
    [
        // Notes: the four guards of 1440-1452, then the two reply shapes.
        new()
        {
            Name = "notes-local-success",
            CallDescription = "NotesUpdate(view, Subject, \"" + Note + "\")",
            Actor = Actor.Local,
            Presence = Kind.Absent,
            Reply = NoteAccepted,
            Posts = 1,
            Endpoint = "local",
            Call = rig => rig.Module.NotesUpdate(rig.View, Subject, Note),
        },
        new()
        {
            Name = "notes-local-refused",
            CallDescription = "NotesUpdate(view, Subject, \"" + Note + "\")",
            Actor = Actor.Local,
            Presence = Kind.Absent,
            Reply = SettingsRefused,
            ReplyNote = "a notes write answered with the preferences refusal: 318-319 and "
                + "322-328 are the two paths UserProfilesHandlers.NotesUpdate sets an error "
                + "on, and -32604 is the shape every refusal carries",
            Posts = 1,
            Endpoint = "local",
            Call = rig => rig.Module.NotesUpdate(rig.View, Subject, Note),
        },
        new()
        {
            Name = "notes-no-result-refused",
            CallDescription = "NotesUpdate(view, Subject, \"" + Note + "\")",
            Actor = Actor.Local,
            Presence = Kind.Absent,
            Reply = NoResult,
            ReplyNote = "the ref object overload: JsonRpcRequestManager.cs 113-118 refuses "
                + "a reply with no result member, and UserProfilesHandlers.NotesUpdate "
                + "338-339 is the path that answers a failed write with exactly that reply — "
                + "docs/tranquillity-bugs/notesupdate-returns-true-when-the-write-failed.md",
            Posts = 1,
            Endpoint = "local",
            Call = rig => rig.Module.NotesUpdate(rig.View, Subject, Note),
        },
        new()
        {
            Name = "notes-npc-root-refused",
            CallDescription = "NotesUpdate(view, Npc, \"" + Note + "\") with a root NPC in the graph",
            Actor = Actor.Local,
            Presence = Kind.NpcRoot,
            PresenceId = Npc,
            Reply = NoteAccepted,
            ReplyNote = "no post is made, so the reply is not reached",
            Posts = 0,
            Call = rig => rig.Module.NotesUpdate(rig.View, Npc, Note),
        },
        new()
        {
            Name = "notes-npc-child-proceeds",
            CallDescription = "NotesUpdate(view, Npc, \"" + Note + "\") with a child NPC in the graph",
            Actor = Actor.Local,
            Presence = Kind.NpcChild,
            PresenceId = Npc,
            Reply = NoteAccepted,
            Posts = 1,
            Endpoint = "local",
            Call = rig => rig.Module.NotesUpdate(rig.View, Npc, Note),
        },
        new()
        {
            Name = "notes-presence-not-an-npc-proceeds",
            CallDescription = "NotesUpdate(view, Subject, \"" + Note + "\") with a resident in the graph",
            Actor = Actor.Local,
            Presence = Kind.User,
            PresenceId = Subject,
            Reply = NoteAccepted,
            Posts = 1,
            Endpoint = "local",
            Call = rig => rig.Module.NotesUpdate(rig.View, Subject, Note),
        },
        new()
        {
            Name = "notes-mrosim-silent",
            CallDescription = "NotesUpdate(view, Constants.m_MrOpenSimID, \"" + Note + "\")",
            Actor = Actor.Local,
            Presence = Kind.Absent,
            Reply = NoteAccepted,
            ReplyNote = "no post is made, so the reply is not reached",
            Posts = 0,
            Call = rig => rig.Module.NotesUpdate(rig.View, MrOpenSim, Note),
        },
        new()
        {
            Name = "notes-home-success",
            CallDescription = "NotesUpdate(view, Subject, \"" + Note + "\") for a visitor with a home profile address",
            Actor = Actor.Home,
            Presence = Kind.Absent,
            Reply = NoteAccepted,
            Posts = 1,
            Endpoint = "home",
            Call = rig => rig.Module.NotesUpdate(rig.View, Subject, Note),
        },
        new()
        {
            Name = "notes-nohome-silent",
            CallDescription = "NotesUpdate(view, Subject, \"" + Note + "\") for a visitor with no home profile address",
            Actor = Actor.NoHome,
            Presence = Kind.Absent,
            Reply = NoteAccepted,
            ReplyNote = "no post is made, so the reply is not reached",
            Posts = 0,
            Call = rig => rig.Module.NotesUpdate(rig.View, Subject, Note),
        },

        // Classified: the flush of 851-859, the foreign refusal of 834-838, and
        // the two reply shapes.
        new()
        {
            Name = "classified-local-success-flushes-classifieds-and-leaves-picks",
            CallDescription = "ClassifiedDelete(ClassB, view) over a cache entry holding both picks and both classifieds",
            Actor = Actor.Local,
            Presence = Kind.Absent,
            SeedPicks = true,
            SeedClassifieds = true,
            Reply = NoResult,
            Posts = 1,
            Endpoint = "local",
            Call = rig => rig.Module.ClassifiedDelete(ClassB, rig.View),
        },
        new()
        {
            Name = "classified-local-refused-leaves-the-cache",
            CallDescription = "ClassifiedDelete(ClassB, view) over a cache entry holding both picks and both classifieds",
            Actor = Actor.Local,
            Presence = Kind.Absent,
            SeedPicks = true,
            SeedClassifieds = true,
            Reply = DataRefused,
            Posts = 1,
            Endpoint = "local",
            Call = rig => rig.Module.ClassifiedDelete(ClassB, rig.View),
        },
        new()
        {
            Name = "classified-local-no-result-accepted",
            CallDescription = "ClassifiedDelete(ClassB, view) over a cache entry holding both picks and both classifieds",
            Actor = Actor.Local,
            Presence = Kind.Absent,
            SeedPicks = true,
            SeedClassifieds = true,
            Reply = NoResult,
            ReplyNote = "the ref OSD overload: JsonRpcRequestManager.cs 167-183 accepts the "
                + "same reply and never reads result",
            Posts = 1,
            Endpoint = "local",
            Call = rig => rig.Module.ClassifiedDelete(ClassB, rig.View),
        },
        new()
        {
            Name = "classified-local-no-cache-entry",
            CallDescription = "ClassifiedDelete(ClassB, view) with no cache entry for the viewer",
            Actor = Actor.Local,
            Presence = Kind.Absent,
            Reply = NoResult,
            Posts = 1,
            Endpoint = "local",
            Call = rig => rig.Module.ClassifiedDelete(ClassB, rig.View),
        },
        new()
        {
            Name = "classified-home-modal-refusal",
            CallDescription = "ClassifiedDelete(ClassB, view) for a visitor with a home profile address",
            Actor = Actor.Home,
            Presence = Kind.Absent,
            SeedPicks = true,
            SeedClassifieds = true,
            Reply = NoResult,
            ReplyNote = "no post is made, so the reply is not reached",
            Posts = 0,
            Call = rig => rig.Module.ClassifiedDelete(ClassB, rig.View),
        },
        new()
        {
            Name = "classified-nohome-silent",
            CallDescription = "ClassifiedDelete(ClassB, view) for a visitor with no home profile address",
            Actor = Actor.NoHome,
            Presence = Kind.Absent,
            SeedPicks = true,
            SeedClassifieds = true,
            Reply = NoResult,
            ReplyNote = "no post is made, so the reply is not reached",
            Posts = 0,
            Call = rig => rig.Module.ClassifiedDelete(ClassB, rig.View),
        },

        // Picks: the cache of 1369-1378 and the reply of 1379-1382, which only a
        // success reaches.
        new()
        {
            Name = "picks-local-success-empty-cache",
            CallDescription = "PickDelete(view, PickB) with no cache entry for the viewer",
            Actor = Actor.Local,
            Presence = Kind.Absent,
            Reply = NoResult,
            Posts = 1,
            Endpoint = "local",
            Call = rig => rig.Module.PickDelete(rig.View, PickB),
        },
        new()
        {
            Name = "picks-local-success-leaves-the-other-picks",
            CallDescription = "PickDelete(view, PickB) over a cache entry holding three picks and both classifieds",
            Actor = Actor.Local,
            Presence = Kind.Absent,
            SeedPicks = true,
            SeedClassifieds = true,
            Reply = NoResult,
            Posts = 1,
            Endpoint = "local",
            Call = rig => rig.Module.PickDelete(rig.View, PickB),
        },
        new()
        {
            Name = "picks-local-refused-alerts-and-leaves-the-cache",
            CallDescription = "PickDelete(view, PickB) over a cache entry holding three picks and both classifieds",
            Actor = Actor.Local,
            Presence = Kind.Absent,
            SeedPicks = true,
            SeedClassifieds = true,
            Reply = DataRefused,
            ReplyNote = "a picks delete answered with the classified refusal: the one text "
                + "both deletes share",
            Posts = 1,
            Endpoint = "local",
            Call = rig => rig.Module.PickDelete(rig.View, PickB),
        },
        new()
        {
            Name = "picks-local-no-result-accepted",
            CallDescription = "PickDelete(view, PickB) over a cache entry holding three picks and both classifieds",
            Actor = Actor.Local,
            Presence = Kind.Absent,
            SeedPicks = true,
            SeedClassifieds = true,
            Reply = NoResult,
            ReplyNote = "the ref OSD overload: JsonRpcRequestManager.cs 167-183 accepts the "
                + "same reply and never reads result",
            Posts = 1,
            Endpoint = "local",
            Call = rig => rig.Module.PickDelete(rig.View, PickB),
        },
        new()
        {
            Name = "picks-local-absent-from-the-cache",
            CallDescription = "PickDelete(view, PickAbsent) over a cache entry holding three "
                + "picks, PickAbsent being one the list does not hold",
            Actor = Actor.Local,
            Presence = Kind.Absent,
            SeedPicks = true,
            SeedClassifieds = true,
            Reply = NoResult,
            Posts = 1,
            Endpoint = "local",
            Call = rig => rig.Module.PickDelete(rig.View, PickAbsent),
        },
        new()
        {
            Name = "picks-home-success",
            CallDescription = "PickDelete(view, PickB) for a visitor with a home profile address",
            Actor = Actor.Home,
            Presence = Kind.Absent,
            SeedPicks = true,
            SeedClassifieds = true,
            Reply = NoResult,
            Posts = 1,
            Endpoint = "home",
            Call = rig => rig.Module.PickDelete(rig.View, PickB),
        },
        new()
        {
            Name = "picks-nohome-silent",
            CallDescription = "PickDelete(view, PickB) for a visitor with no home profile address",
            Actor = Actor.NoHome,
            Presence = Kind.Absent,
            SeedPicks = true,
            SeedClassifieds = true,
            Reply = NoResult,
            ReplyNote = "no post is made, so the reply is not reached",
            Posts = 0,
            Call = rig => rig.Module.PickDelete(rig.View, PickB),
        },

        // Preferences: the log at 1503 and the alert at 1504, the one of the four the
        // pin logs before it answers.
        new()
        {
            Name = "preferences-local-success",
            CallDescription = "UpdateUserPreferences(true, true, view)",
            Actor = Actor.Local,
            Presence = Kind.Absent,
            Reply = PreferencesAccepted,
            ReplyNote = "the region posts no EMail (UserProfileModule.cs 1489-1494), so the "
                + "echoed result carries two members and not the row's three",
            Posts = 1,
            Endpoint = "local",
            Call = rig => rig.Module.UpdateUserPreferences(true, true, rig.View),
        },
        new()
        {
            Name = "preferences-local-refused",
            CallDescription = "UpdateUserPreferences(true, true, view)",
            Actor = Actor.Local,
            Presence = Kind.Absent,
            Reply = SettingsRefused,
            Posts = 1,
            Endpoint = "local",
            Call = rig => rig.Module.UpdateUserPreferences(true, true, rig.View),
        },
        new()
        {
            Name = "preferences-local-no-result-refused",
            CallDescription = "UpdateUserPreferences(true, true, view)",
            Actor = Actor.Local,
            Presence = Kind.Absent,
            Reply = NoResult,
            ReplyNote = "the ref object overload: JsonRpcRequestManager.cs 113-118 refuses "
                + "a reply with no result member",
            Posts = 1,
            Endpoint = "local",
            Call = rig => rig.Module.UpdateUserPreferences(true, true, rig.View),
        },
        new()
        {
            Name = "preferences-home-success",
            CallDescription = "UpdateUserPreferences(true, true, view) for a visitor with a home profile address",
            Actor = Actor.Home,
            Presence = Kind.Absent,
            Reply = PreferencesAccepted,
            ReplyNote = "the region posts no EMail (UserProfileModule.cs 1489-1494), so the "
                + "echoed result carries two members and not the row's three",
            Posts = 1,
            Endpoint = "home",
            Call = rig => rig.Module.UpdateUserPreferences(true, true, rig.View),
        },
        new()
        {
            Name = "preferences-nohome-silent",
            CallDescription = "UpdateUserPreferences(true, true, view) for a visitor with no home profile address",
            Actor = Actor.NoHome,
            Presence = Kind.Absent,
            Reply = PreferencesAccepted,
            ReplyNote = "no post is made, so the reply is not reached",
            Posts = 0,
            Call = rig => rig.Module.UpdateUserPreferences(true, true, rig.View),
        },
    ];

    /// <summary>Everything one scenario's run holds: the module, the user management
    /// stand-in for it, the client the handler answers, and the two recorders whose
    /// posts are read back afterwards.</summary>
    sealed class Rig : IDisposable
    {
        public UserProfileModule Module;
        public UserManagementModule Management;
        public LLClientView View;
        public Recorder Local;
        public Recorder Home;

        /// <summary>The state `ModuleState` read back after `RegionLoaded`.</summary>
        public JsonObject State;

        public void Dispose()
        {
            // The caches start a purge timer on their first add (ExpiringCacheOS.cs
            // 65-68 and 152-166), and a run that leaves one behind leaves a thread.
            DisposeProfilesCache(Module);
            Management.Dispose();
        }
    }

    /// <summary>One scenario, end to end: the rig is built, the cache is read, the
    /// handler runs, the cache is read again, and everything the recorders and the
    /// capture held is written out.</summary>
    static JsonObject Observe(Scenario spec, Recorder local, Recorder home, string localUri, string homeUrl)
    {
        lock (local.Posts)
        {
            local.Posts.Clear();
        }

        lock (home.Posts)
        {
            home.Posts.Clear();
        }

        Capture.Clear();

        var rig = Build(spec, local, home, localUri, homeUrl);
        JsonNode before = CacheState(rig.Module);

        string threw = null;
        try
        {
            spec.Call(rig);
        }
        catch (Exception error)
        {
            threw = error.GetType().Name;
        }

        var row = new JsonObject
        {
            ["name"] = spec.Name,
            ["actor"] = Name(spec.Actor),
            ["presence"] = Name(spec.Presence),
            ["call"] = spec.CallDescription,
            ["reply"] = spec.Reply.Name,
            ["reply_source"] = spec.Reply.Source,
            ["reply_note"] = spec.ReplyNote,
            ["cache_before"] = before,
            ["cache_after"] = CacheState(rig.Module),
        };

        var heard = new List<Post>();
        lock (local.Posts)
        {
            heard.AddRange(local.Posts);
        }

        lock (home.Posts)
        {
            heard.AddRange(home.Posts);
        }

        var posts = new JsonArray();
        foreach (Post post in heard)
        {
            posts.Add(Posted(post));
        }

        row["posts"] = posts;

        var sent = new JsonArray();
        var packets = new JsonArray();
        foreach (Packet packet in Capture.Sent)
        {
            sent.Add(Name(packet.Type));
            JsonObject decoded = packet switch
            {
                AgentAlertMessagePacket alert => Alert(alert),
                AvatarPicksReplyPacket picks => PicksReply(picks),
                _ => null,
            };
            if (decoded is null)
            {
                // A packet the four handlers have no reason to send is named rather
                // than decoded, so an unrecognised one cannot pass as silence.
                packets.Add(new JsonObject { ["kind"] = Name(packet.Type), ["unexpected"] = packet.Type.ToString() });
            }
            else
            {
                decoded["kind"] = Name(packet.Type);
                packets.Add(decoded);
            }
        }

        // Silence is a witness of its own, so both arrays go out whether or not the
        // capture held anything.
        row["sent"] = sent;
        row["packets"] = packets;
        row["threw"] = threw;

        rig.Dispose();

        // A stub that threw would answer with a reply this scenario never asked for, and
        // the server swallows the throw and only logs it (BaseHttpServer.cs 594-597), so
        // the reason travels on the post and is surfaced here rather than recorded as a
        // plausible wrong answer.
        foreach (Post post in heard)
        {
            if (post.Threw is not null)
            {
                throw new InvalidOperationException($"{spec.Name}: the {post.Endpoint} stub threw {post.Threw}");
            }
        }

        if (posts.Count != spec.Posts)
        {
            // The two facts that say why a scenario's posts are not the number it
            // asked for: what the handler threw on the way, and what its viewer was
            // sent instead. A post that never left the region is a refusal the
            // handler answered with an alert, and this is what tells the two apart.
            throw new InvalidOperationException(
                $"{spec.Name}: {posts.Count} post(s) reached the stub, expected {spec.Posts}; "
                + $"the handler threw {(threw ?? "nothing")} and the viewer was sent {Describe(sent)}");
        }

        // A handler that threw is a row this recording cannot carry. Where the
        // scenario asked for a post the guard above has already refused it and named
        // the throw; where it asked for none, the throw leaves `posts`, `sent` and
        // `packets` empty exactly as the refusal the handler would have answered with
        // does, so the row would record a silence that is not one and every reader of
        // it would take the throw for that refusal. The four handlers answer a refusal
        // with an alert and a return rather than an exception, so a throw here is a
        // change in the pin and not a fact about the write.
        if (threw is not null)
        {
            throw new InvalidOperationException($"{spec.Name}: the pinned handler threw {threw}");
        }

        if (spec.Posts == 1)
        {
            string endpoint = posts.Count == 1 ? EndpointOf(posts[0]) : "";
            if (endpoint != spec.Endpoint)
            {
                throw new InvalidOperationException(
                    $"{spec.Name}: the post went to {endpoint}, expected {spec.Endpoint}");
            }
        }

        return row;
    }

    static string EndpointOf(JsonNode post) => post as JsonObject is { } objectRow
        && objectRow["endpoint"] is JsonValue value
            ? value.GetValue<string>()
            : throw new InvalidOperationException("a recorded post names no endpoint");

    /// <summary>The packet names one row holds, for a failure message that has to say
    /// what the viewer was sent beside the posts that did not arrive.</summary>
    static string Describe(JsonArray sent) =>
        sent.Count == 0
            ? "nothing"
            : string.Join(", ", sent.Select(node => node is null ? "?" : node.GetValue<string>()));

    /// <summary>The rig one scenario runs on: the scene and its graph, a real user
    /// management module holding the actor's cache row on the scene's module table,
    /// the module `RegionLoaded` has loaded and enabled against it, the profile
    /// service URL `Initialise` would have left, and the client the handler answers.</summary>
    static Rig Build(Scenario spec, Recorder local, Recorder home, string localUri, string homeUrl)
    {
        // The graph the scene answers presences from: `GetScenePresence` (Scene.cs
        // 5725) is one indexed lookup behind a reader-writer lock, and both of its
        // fields are assigned in the constructor this skips.
        var graph = (SceneGraph)RuntimeHelpers.GetUninitializedObject(typeof(SceneGraph));
        SetField(graph, "m_scenePresencesLock", new ReaderWriterLockSlim());
        var map = new Dictionary<UUID, ScenePresence>();
        ScenePresence presence = null;
        if (spec.Presence != Kind.Absent)
        {
            presence = (ScenePresence)RuntimeHelpers.GetUninitializedObject(typeof(ScenePresence));
            SetPrivate(presence, "IsNPC", spec.Presence is Kind.NpcRoot or Kind.NpcChild);
            presence.IsChildAgent = spec.Presence == Kind.NpcChild;
            map[spec.PresenceId] = presence;
        }

        SetField(graph, "m_scenePresenceMap", map);

        var scene = (Scene)RuntimeHelpers.GetUninitializedObject(typeof(Scene));
        SetField(scene, "m_sceneGraph", graph);

        var module = new UserProfileModule();
        InvokePrivateSetter(module, "Scene", scene);
        SetPrivate(module, "Enabled", true);
        bool enabledBefore = module.Enabled;
        // The canonical form `Initialise` stores at 303, computed once in `Run` beside
        // the check that makes it throw; `uri_form` records it for a fixed sample.
        module.ProfileServerUri = localUri;

        var management = (UserManagementModule)RuntimeHelpers.GetUninitializedObject(typeof(UserManagementModule));
        SetField(management, "m_Scenes", new List<Scene> { scene });
        SetField(management, "m_userCacheByID", new ExpiringCacheOS<UUID, UserData>(120000));
        SetField(management, "m_userAccountService", null);
        SetField(management, "m_gridUserService", null);
        SeedManagement(management, spec.Actor, homeUrl);

        // The two fields `RegionLoaded` reads that the constructor this skips leaves
        // unset: the module table `RequestModuleInterface<T>` (SceneBase.cs 493-499)
        // answers from, and the event manager 378-379 subscribes two events on. The
        // table holds `IUserManagement` and nothing else, so 368's `IGroupsModule`
        // answers null and 370's does not.
        SetField(scene, "m_eventManager", new EventManager());
        SetField(
            scene,
            "ModuleInterfaces",
            new Dictionary<Type, List<object>> { [typeof(IUserManagement)] = new List<object> { management } });

        // The pin's own route into the state the four writes need, at 363-380 and not
        // a write to the private field 370 assigns: 365-366's `!Enabled` return is why
        // `Enabled` is set above, and 371-376's disable — "UserManagementModule not
        // loaded. Profiles Disabled" — is what a scene whose table held no
        // `IUserManagement` would take, so the read-backs in `ModuleState` are what
        // tells a loaded build from a disabled one instead of assuming it.
        module.RegionLoaded(scene);
        JsonObject state = ModuleState(module, management, scene, localUri, enabledBefore);

        if (spec.SeedPicks || spec.SeedClassifieds)
        {
            SeedProfilesCache(module, spec);
        }

        // The client the handler answers. `m_agentId` is the viewer's, so the alert and
        // the picks reply carry the viewer, and `m_udpServer` keeps the packets instead
        // of writing them. `DebugPacketLevel` stays zero, which is what keeps the
        // logging branch off `m_scene` (LLClientView.cs 12939-12968).
        var view = (LLClientView)RuntimeHelpers.GetUninitializedObject(typeof(LLClientView));
        SetField(view, "m_agentId", Viewer);
        SetField(view, "m_udpServer", RuntimeHelpers.GetUninitializedObject(typeof(Capture)));

        return new Rig
        {
            Module = module,
            Management = management,
            View = view,
            Local = local,
            Home = home,
            State = state,
        };
    }

    /// <summary>The state `Build` held the module in, read back rather than assumed.
    /// Every scenario's build runs these checks and one that fails throws, so the
    /// fixture's single `module_state` record is the shape all twenty-seven were held
    /// to and not the shape one of them happened to have.</summary>
    static JsonObject ModuleState(
        UserProfileModule module,
        UserManagementModule management,
        Scene scene,
        string localUri,
        bool enabledBefore)
    {
        object assigned = GetField(module, "m_userManagementModule");
        object groups = GetField(module, "m_groupsModule");
        EventManager events = module.Scene.EventManager;
        var state = new JsonObject
        {
            ["route"] = "UserProfileModule.RegionLoaded (UserProfileModule.cs 363-380), "
                + "the assignment at 370 and the two subscriptions at 378-379",
            ["initialise_called"] = false,
            ["initialise_reason"] = "UserProfileModule.Initialise (275-315) reaches "
                + "MainConsole.Instance.Commands at 310-313 and MainConsole.Instance is an "
                + "unset static field (MainConsole.cs 32, 34-38), so it throws at 301 before "
                + "314 sets Enabled; the two fields it would have left are set here and "
                + "297-304's canonicalisation is measured under uri_form",
            ["enabled_before_region_loaded"] = enabledBefore,
            ["enabled_after_region_loaded"] = module.Enabled,
            ["user_management_module_is_the_rigs"] = ReferenceEquals(assigned, management),
            ["groups_module_is_null"] = groups is null,
            ["on_new_client_subscribed"] = GetField(events, "OnNewClient") is not null,
            ["on_client_closed_subscribed"] = GetField(events, "OnClientClosed") is not null,
            ["scene_is_the_built_one"] = ReferenceEquals(module.Scene, scene),
            ["profile_server_uri_is_the_stub_s_canonical_form"] = module.ProfileServerUri == localUri,
        };

        // The seven a build in the wrong state would answer false to, and a run that
        // recorded them would be recording the disabled module's behaviour — 371-376
        // leaves `Enabled` clear and no subscription at all, which is the state
        // docs/found/Q861.md 15 proposes as its own item and this recording is not.
        foreach (string required in new[]
        {
            "enabled_before_region_loaded",
            "enabled_after_region_loaded",
            "user_management_module_is_the_rigs",
            "groups_module_is_null",
            "on_new_client_subscribed",
            "on_client_closed_subscribed",
            "scene_is_the_built_one",
            "profile_server_uri_is_the_stub_s_canonical_form",
        })
        {
            if (state[required] is not JsonValue value || value.GetValue<bool>() is not true)
            {
                throw new InvalidOperationException($"the module is not in the loaded state: {required}");
            }
        }

        return state;
    }

    /// <summary>The actor's row in the user cache, seeded through the pin's public
    /// `AddUser` (1084-1101) and then, for a visitor with a home profile address, given
    /// the server URLs the pin's own no-HTTP path (910-920) reads.</summary>
    static void SeedManagement(UserManagementModule management, Actor actor, string homeUrl)
    {
        bool local = actor == Actor.Local;
        management.AddUser(new UserAccount
        {
            PrincipalID = Viewer,
            FirstName = "Test",
            LastName = "Resident",
            Email = "resident@example.invalid",
            LocalToGrid = local,
            DisplayName = "Test Resident",
            NameChanged = 0,
        });

        if (actor != Actor.Home)
        {
            return;
        }

        if (!management.GetUser(Viewer, out UserData data) || data is null)
        {
            throw new InvalidOperationException("the seeded visitor did not read back from the user cache");
        }

        data.ServerURLs = new Dictionary<string, object> { ["ProfileServerURI"] = homeUrl };
    }

    /// <summary>The viewer's profile cache entry, with the picks and the classifieds
    /// the scenarios name. Both dictionaries are added through the pin's own
    /// `Add`, whose 60-second window is longer than a run.</summary>
    static void SeedProfilesCache(UserProfileModule module, Scenario spec)
    {
        ExpiringCacheOS<UUID, UserProfileCacheEntry> cache = ProfilesCache(module);
        var entry = new UserProfileCacheEntry();
        if (spec.SeedPicks)
        {
            entry.picksList = new Dictionary<UUID, string>
            {
                [PickA] = PickAName,
                [PickB] = PickBName,
                [PickC] = PickCName,
            };
            entry.picks = new Dictionary<UUID, UserProfilePick>
            {
                [PickA] = new UserProfilePick { PickId = PickA, CreatorId = Viewer, Name = PickAName, TopPick = true },
                [PickB] = new UserProfilePick { PickId = PickB, CreatorId = Viewer, Name = PickBName, TopPick = false },
                [PickC] = new UserProfilePick { PickId = PickC, CreatorId = Viewer, Name = PickCName, TopPick = false },
            };
        }

        if (spec.SeedClassifieds)
        {
            entry.classifiedsLists = new Dictionary<UUID, string>
            {
                [ClassA] = ClassAName,
                [ClassB] = ClassBName,
            };
            entry.classifieds = new Dictionary<UUID, UserClassifiedAdd>
            {
                [ClassA] = new UserClassifiedAdd { ClassifiedId = ClassA, CreatorId = Viewer, Name = ClassAName },
                [ClassB] = new UserClassifiedAdd { ClassifiedId = ClassB, CreatorId = Viewer, Name = ClassBName },
            };
        }

        cache.Add(Viewer, entry, 60000);
    }

    /// <summary>What the viewer's cache entry holds, read back after the run so a
    /// flush is witnessed as a change and not assumed from the handler's source. The
    /// four dictionaries are recorded as present-or-nulled and their contents sorted by
    /// id, because a dictionary's order is its insertion order and the scenarios seed
    /// them in more than one place.</summary>
    static JsonObject CacheState(UserProfileModule module)
    {
        ExpiringCacheOS<UUID, UserProfileCacheEntry> cache = ProfilesCache(module);
        if (!cache.TryGetValue(Viewer, out UserProfileCacheEntry entry) || entry is null)
        {
            return new JsonObject { ["present"] = false };
        }

        return new JsonObject
        {
            ["present"] = true,
            ["picks_list"] = Strings(entry.picksList),
            ["picks_list_nulled"] = entry.picksList is null,
            ["picks"] = TypedPicks(entry.picks),
            ["picks_nulled"] = entry.picks is null,
            ["classifieds_list"] = Strings(entry.classifiedsLists),
            ["classifieds_list_nulled"] = entry.classifiedsLists is null,
            ["classifieds"] = Classifieds(entry.classifieds),
            ["classifieds_nulled"] = entry.classifieds is null,
        };
    }

    static JsonArray Strings(Dictionary<UUID, string> values)
    {
        var rows = new JsonArray();
        if (values is null)
        {
            return rows;
        }

        foreach ((UUID id, string name) in values.OrderBy(pair => pair.Key.ToString(), StringComparer.Ordinal))
        {
            rows.Add(new JsonArray { Lower(id), name });
        }

        return rows;
    }

    static JsonArray TypedPicks(Dictionary<UUID, UserProfilePick> values)
    {
        var rows = new JsonArray();
        if (values is null)
        {
            return rows;
        }

        foreach ((UUID id, UserProfilePick pick) in values.OrderBy(pair => pair.Key.ToString(), StringComparer.Ordinal))
        {
            rows.Add(new JsonObject
            {
                ["id"] = Lower(id),
                ["creator"] = Lower(pick.CreatorId),
                ["name"] = pick.Name,
                ["top"] = pick.TopPick,
            });
        }

        return rows;
    }

    static JsonArray Classifieds(Dictionary<UUID, UserClassifiedAdd> values)
    {
        var rows = new JsonArray();
        if (values is null)
        {
            return rows;
        }

        foreach ((UUID id, UserClassifiedAdd classified) in values.OrderBy(pair => pair.Key.ToString(), StringComparer.Ordinal))
        {
            rows.Add(new JsonObject
            {
                ["id"] = Lower(id),
                ["creator"] = Lower(classified.CreatorId),
                ["name"] = classified.Name,
            });
        }

        return rows;
    }

    static ExpiringCacheOS<UUID, UserProfileCacheEntry> ProfilesCache(UserProfileModule module)
    {
        FieldInfo field = typeof(UserProfileModule).GetField(
            "m_profilesCache", BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public)
            ?? throw new InvalidOperationException("UserProfileModule has no m_profilesCache");
        return field.GetValue(module) as ExpiringCacheOS<UUID, UserProfileCacheEntry>
            ?? throw new InvalidOperationException("UserProfileModule.m_profilesCache is not a profile cache");
    }

    static void DisposeProfilesCache(UserProfileModule module) => ProfilesCache(module).Dispose();

    /// <summary>The (171) exactly as `SendAgentAlertMessage` (LLClientView.cs
    /// 3232-3244) filled it: the slash it prepends to a non-modal message that is not
    /// one of the four it exempts, the text `Util.StringToBytes256` made of it, and the
    /// modal flag the handler passed.</summary>
    static JsonObject Alert(AgentAlertMessagePacket packet)
    {
        var row = Wire(packet);
        row["agent_id"] = Lower(packet.AgentData.AgentID);
        row["modal"] = packet.AlertData.Modal;
        byte[] message = packet.AlertData.Message;
        string text = TrimZeros(Encoding.UTF8.GetString(message));
        row["message_hex"] = Hex(message);
        row["message_len"] = message.Length;
        row["message_text"] = text;
        row["message_units"] = text.Length;
        return row;
    }

    /// <summary>The (1474) exactly as `SendAvatarPicksReply` (LLClientView.cs
    /// 4374-4409) filled it: the target, then the picks sorted by name, each cut to the
    /// width the reply's own count allows and capped at 128.</summary>
    static JsonObject PicksReply(AvatarPicksReplyPacket packet)
    {
        var row = Wire(packet);
        row["agent_id"] = Lower(packet.AgentData.AgentID);
        row["target_id"] = Lower(packet.AgentData.TargetID);
        var data = new JsonArray();
        if (packet.Data is not null)
        {
            foreach (AvatarPicksReplyPacket.DataBlock block in packet.Data)
            {
                if (block is null)
                {
                    continue;
                }

                string name = TrimZeros(Encoding.UTF8.GetString(block.PickName));
                data.Add(new JsonObject
                {
                    ["pick_id"] = Lower(block.PickID),
                    ["pick_name_hex"] = Hex(block.PickName),
                    ["pick_name_len"] = block.PickName.Length,
                    ["pick_name_text"] = name,
                    ["pick_name_units"] = name.Length,
                });
            }
        }

        row["data"] = data;
        row["data_count"] = data.Count;
        return row;
    }

    /// <summary>
    /// The bytes one packet is worth on the wire: the pinned OpenMetaverse's own
    /// <c>ToBytes</c>, then <c>Helpers.ZeroEncode</c> over it, the two calls the send
    /// path makes (<c>LLUDPServer.cs</c> 705 and 763-794). The capture overrides
    /// <c>SendPacket</c> (687-709) and so collects the packet before either call, which
    /// is why the two lengths are this run's own serialisation and not one the final
    /// send reported. The buffer is sized from the packet rather than fixed at the MTU
    /// because a picks reply of twenty names is wider than one datagram.
    /// </summary>
    static JsonObject Wire(Packet packet)
    {
        byte[] plain = packet.ToBytes();
        byte[] buffer = new byte[Math.Max(1400, plain.Length + 64)];
        int zero = Helpers.ZeroEncode(plain, plain.Length, buffer);
        return new JsonObject
        {
            ["type"] = packet.Type.ToString(),
            ["zerocoded"] = packet.Header.Zerocoded,
            ["plain_hex"] = Hex(plain),
            ["plain_len"] = plain.Length,
            ["zero_hex"] = Hex(buffer, zero),
            ["zero_len"] = zero,
        };
    }

    /// <summary>One post, as the pinned `WebUtil` put it on the wire and as the stub
    /// received it.</summary>
    static JsonObject Posted(Post post)
    {
        string body = Mask(post.Body, out int bodyHits);
        string reply = Mask(post.Reply, out int replyHits);
        return new JsonObject
        {
            ["endpoint"] = post.Endpoint,
            ["path"] = post.Path,
            ["http_method"] = post.HttpMethod,
            ["jsonrpc_method"] = post.JsonRpcMethod,
            ["content_type"] = post.ContentType,
            ["header_names"] = new JsonArray(
                post.HeaderNames.Select(name => (JsonNode)JsonValue.Create(name)).ToArray()),
            ["header_names_cut"] = post.HeaderNamesCut,
            ["request_id_is_digits"] = post.RequestIdDigits,
            ["status"] = post.Status,
            ["body"] = body,
            ["body_len"] = post.BodyLen,
            ["body_cut"] = post.BodyCut,
            ["content_length"] = post.ContentLength,
            ["reply"] = reply,
            ["reply_len"] = post.ReplyLen,
            ["reply_cut"] = post.ReplyCut,
            ["dispatch_keys"] = new JsonObject
            {
                ["opensim_remote_address"] = post.DispatchAddress,
                ["opensim_llhttp_request"] = post.DispatchShardMarker,
            },
            ["id_masked"] = new JsonObject { ["body"] = bodyHits == 1, ["reply"] = replyHits == 1 },
            ["threw"] = post.Threw,
        };
    }

    /// <summary>The posted `id` and the `id` the reply echoes, both
    /// `UUID.Random().ToString()` at `UserProfileModule.cs` 844, 1362, 1464 and 1501,
    /// replaced by the placeholder, which is the same length. A text with no id carries
    /// none to mask and one with more than one is not the shape the pin writes, so
    /// `id_masked` says whether each of the two matched exactly once.</summary>
    static string Mask(string text, out int hits)
    {
        hits = text is null ? 0 : IdMember.Matches(text).Count;
        return hits == 0 ? text : IdMember.Replace(text, _ => "\"id\":\"" + IdPlaceholder + "\"");
    }

    static string Name(PacketType type) => type switch
    {
        PacketType.AgentAlertMessage => "alert",
        PacketType.AvatarPicksReply => "picks_reply",
        _ => type.ToString(),
    };

    static string Name(Actor actor) => actor switch
    {
        Actor.Local => "local-resident",
        Actor.Home => "visitor-with-home-profile-address",
        _ => "visitor-without-home-profile-address",
    };

    static string Name(Kind kind) => kind switch
    {
        Kind.NpcRoot => "npc-root",
        Kind.NpcChild => "npc-child",
        Kind.User => "resident",
        _ => "absent",
    };

    static string Lower(UUID value) => value.ToString().ToLowerInvariant();

    static string Hex(byte[] bytes) => Convert.ToHexString(bytes).ToLowerInvariant();

    static string Hex(byte[] bytes, int length) => Convert.ToHexString(bytes, 0, length).ToLowerInvariant();

    /// <summary>The text with its trailing zero bytes removed, for reading. The hex
    /// above is the witness; this is not.</summary>
    static string TrimZeros(string text)
    {
        int end = text.Length;
        while (end > 0 && text[end - 1] == '\0')
        {
            --end;
        }

        return text[..end];
    }

    static uint FreePort()
    {
        var probe = new TcpListener(IPAddress.Loopback, 0);
        probe.Start();
        int port = ((IPEndPoint)probe.LocalEndpoint).Port;
        probe.Stop();
        return (uint)port;
    }

    /// <summary>
    /// Set one field of an instance made without its constructor, reading the value
    /// back so a field name that has moved fails here and not later. The walk up the
    /// hierarchy is explicit and `DeclaredOnly` at each step: `Scene.ModuleInterfaces`
    /// is declared on `SceneBase` (79) and `Scene.m_sceneGraph` on `Scene`, and a
    /// lookup that could only find one of the two would set the wrong one silently.
    /// </summary>
    static void SetField(object target, string name, object value)
    {
        FieldInfo field = null;
        for (Type type = target.GetType(); type is not null && field is null; type = type.BaseType)
        {
            field = type.GetField(
                name,
                BindingFlags.Instance
                    | BindingFlags.NonPublic
                    | BindingFlags.Public
                    | BindingFlags.DeclaredOnly);
        }

        if (field is null)
        {
            throw new InvalidOperationException($"{target.GetType().FullName} has no field {name}");
        }

        field.SetValue(target, value);
        object stored = field.GetValue(target);
        if (!ReferenceEquals(stored, value) && !Equals(stored, value))
        {
            throw new InvalidOperationException(
                $"{target.GetType().FullName}.{name} did not take the value given");
        }
    }

    /// <summary>Read one field of an instance, walking the hierarchy as
    /// `SetField` does. This reads the two event backing fields
    /// `RegionLoaded` subscribes at 378-379, which a public event exposes no getter
    /// for from outside its declaring class.</summary>
    static object GetField(object target, string name)
    {
        for (Type type = target.GetType(); type is not null; type = type.BaseType)
        {
            FieldInfo field = type.GetField(
                name,
                BindingFlags.Instance
                    | BindingFlags.NonPublic
                    | BindingFlags.Public
                    | BindingFlags.DeclaredOnly);
            if (field is not null)
            {
                return field.GetValue(target);
            }
        }

        throw new InvalidOperationException($"{target.GetType().FullName} has no field {name}");
    }

    /// <summary>Set one auto-property through its private setter, as `region-write-oracle` does.</summary>
    static void SetPrivate(object target, string name, bool value)
    {
        PropertyInfo property = target.GetType().GetProperty(name)
            ?? throw new InvalidOperationException($"{target.GetType().FullName} has no {name}");
        MethodInfo setter = property.GetSetMethod(nonPublic: true)
            ?? throw new InvalidOperationException($"{name} has no private setter");
        setter.Invoke(target, new object[] { value });
    }

    /// <summary>Invoke one private property setter with a reference value, as
    /// `UserProfileModule.Scene`'s is reached.</summary>
    static void InvokePrivateSetter(object target, string name, object value)
    {
        PropertyInfo property = target.GetType().GetProperty(name)
            ?? throw new InvalidOperationException($"{target.GetType().FullName} has no {name}");
        MethodInfo setter = property.GetSetMethod(nonPublic: true)
            ?? throw new InvalidOperationException($"{name} has no private setter");
        setter.Invoke(target, new object[] { value });
    }

    /// <summary>The reply the two stubs answer the next post with, set once per
    /// scenario.</summary>
    sealed class Answer
    {
        public ServiceReply Shape = NoResult;
    }

    /// <summary>One post as the stub held it: the request line and the headers
    /// `HandleRequest` read, the body the dispatch parsed, and the reply it answered.</summary>
    sealed class Post
    {
        public string Endpoint = "";
        public string Path = "";
        public string HttpMethod = "";
        public string ContentType = "";
        public string[] HeaderNames = [];
        public bool HeaderNamesCut;
        public bool RequestIdDigits;

        /// <summary>The `Content-Length` the request carried (WebUtil.cs 634 sets it
        /// from the serialised body, 630), so the posted length is observed and not
        /// counted off the text this file re-serialises.</summary>
        public long ContentLength = -1;

        public int Status;
        public string JsonRpcMethod = "";
        public string Body = "";
        public int BodyLen;
        public bool BodyCut;
        public string Reply = "";
        public int ReplyLen;
        public bool ReplyCut;
        public string DispatchAddress;
        public bool DispatchShardMarker;

        /// <summary>What the stub threw answering this post, if anything. The server
        /// catches everything a handler throws and only logs it (BaseHttpServer.cs
        /// 594-597), so without this a failed stub would leave a wrong reply and no
        /// reason, and `Observe` throws on a post that carries one.</summary>
        public string Threw;
    }

    /// <summary>
    /// One endpoint: a loopback `BaseHttpServer` carrying the four method names the
    /// pin's own connectors register (`UserProfilesConnector.cs` 91-101 and
    /// `LocalUserProfilesServiceConnector.cs` 137-147). The override reads the request
    /// line and the headers `ServiceOSDRequest` sets and hands the body on untouched,
    /// because `BaseHttpServer.cs` 1433 is what reads it; a `BaseStreamHandler` at the
    /// root would never be reached at all, 639-701 answering `POST /` from the content
    /// type and returning at 701 before 704's stream-handler lookup.
    /// </summary>
    sealed class Stub : BaseHttpServer
    {
        readonly Recorder recorder;

        public Stub(uint port, Recorder recorder) : base(port)
        {
            ListenIPAddress = IPAddress.Loopback;
            this.recorder = recorder;
        }

        public override void HandleRequest(OSHttpRequest request, OSHttpResponse response)
        {
            recorder.Begin(request);
            base.HandleRequest(request, response);
            recorder.End(response.StatusCode);
        }
    }

    /// <summary>
    /// One endpoint's method table, and the record of every post it took. The dispatch
    /// calls `Answer` at `BaseHttpServer.cs` 1462 with the parsed body and with the
    /// response it has already given an `id` and a version (1447-1452), so the reply
    /// recorded here is the string 1492 serialises and 1493-1494 send.
    /// </summary>
    sealed class Recorder
    {
        /// <summary>The four names both connectors register, and the four the module
        /// posts. A fifth would be a method this fixture does not ask about.</summary>
        static readonly string[] Methods =
        [
            "avatar_notes_update",
            "classified_delete",
            "picks_delete",
            "user_preferences_update",
        ];

        readonly string endpoint;
        readonly Answer answer;

        public readonly List<Post> Posts = [];

        /// <summary>The post in flight. The scenarios run one at a time and a handler
        /// posts at most once, so a second `Begin` before the matching `End` would be a
        /// bug in the run and not a concurrent request.</summary>
        Post current;

        public Recorder(string endpoint, Answer answer)
        {
            this.endpoint = endpoint;
            this.answer = answer;
        }

        /// <summary>Put the four names on the stub this recorder serves. A name the
        /// table already carried would leave one scenario's post answered by another's
        /// handler, so the refusal is the run's and not a wrong reply.</summary>
        public void Register(BaseHttpServer server)
        {
            foreach (string method in Methods)
            {
                if (!server.AddJsonRPCHandler(method, Answer))
                {
                    throw new InvalidOperationException($"{method} was already registered on the {endpoint} stub");
                }
            }
        }

        /// <summary>Hold the request line until the dispatch has parsed the body.</summary>
        public void Begin(OSHttpRequest request)
        {
            if (current is not null)
            {
                throw new InvalidOperationException($"{endpoint}: a second request arrived before the first was answered");
            }

            (string[] names, bool namesCut) = HeaderNameList(request.Headers);

            current = new Post
            {
                Endpoint = endpoint,
                Path = request.UriPath,
                HttpMethod = request.HttpMethod,
                ContentType = request.ContentType,
                HeaderNames = names,
                HeaderNamesCut = namesCut,
                RequestIdDigits = Digits(request.Headers[WebUtil.OSHeaderRequestID]),
                ContentLength = request.ContentLength,
            };
        }

        /// <summary>Write the post out. The status is read after the base call because
        /// 1494 is what sets it, and the JSON-RPC branch sets it to 200 whatever the
        /// service answered — a refusal travels in the body and not in the status.</summary>
        public void End(int status)
        {
            Post post = current ?? throw new InvalidOperationException($"{endpoint}: answered without a request");
            post.Status = status;
            lock (Posts)
            {
                Posts.Add(post);
            }

            current = null;
        }

        /// <summary>The `JsonRPCMethod` the four names are registered to.</summary>
        public bool Answer(OSDMap posted, ref JsonRpcResponse response)
        {
            ServiceReply shape = answer.Shape;
            try
            {
                current.JsonRpcMethod = posted["method"].AsString();

                // The four members `JsonRpcRequestManager.cs` 79-85 and 147-153 build,
                // in that order, and not the map the dispatch handed over: 1459-1460
                // added two keys of its own to it, and those are the service's and not
                // the region's post. They are recorded beside the body instead, which is
                // what tells a post that arrived from one the stub invented.
                var body = new OSDMap
                {
                    ["jsonrpc"] = posted["jsonrpc"],
                    ["id"] = posted["id"],
                    ["method"] = posted["method"],
                    ["params"] = posted["params"],
                };

                (current.Body, current.BodyLen, current.BodyCut) = Bound(OSDParser.SerializeJsonString(body));
                current.DispatchAddress = posted.ContainsKey("__opensim_remote_address")
                    ? posted["__opensim_remote_address"].AsString()
                    : null;
                current.DispatchShardMarker = posted.ContainsKey("__opensim_llhttprequest")
                    && posted["__opensim_llhttprequest"].AsBoolean();

                OSDMap parameters = (OSDMap)posted["params"];
                if (shape.Result is not null)
                {
                    response.Result = shape.Result(parameters);
                }

                if (shape.Code != 0)
                {
                    response.Error.Code = shape.Code;
                    response.Error.Message = shape.Message;
                }

                (current.Reply, current.ReplyLen, current.ReplyCut) = Bound(response.Serialize());
                return shape.Accepted;
            }
            catch (Exception error)
            {
                if (current is not null)
                {
                    current.Threw = error.GetType().Name + ": " + error.Message;
                }

                return false;
            }
        }

        /// <summary>A recorded text cut at `MaxText` with its true length beside it, as
        /// `RedirectCases` cuts the texts its hops carry: the region posts a few hundred
        /// bytes and answers with a few hundred more, so a longer one is not a reply the
        /// four handlers produce and the fixture must not carry it whole.</summary>
        static (string Text, int Length, bool Cut) Bound(string text) =>
            text.Length <= MaxText ? (text, text.Length, false) : (text[..MaxText], text.Length, true);

        /// <summary>The names the request arrived carrying, sorted so the list does not
        /// depend on the order the listener filled them in, and cut at `MaxHeaderNames`
        /// with the cut recorded beside it. `OSHttpRequest.Headers` (85) is the
        /// listener's own collection and nothing else, so a name missing from this list
        /// is a name the handler cannot read either — which is what makes the list a
        /// record of the post and not of what `WebUtil` meant to send.</summary>
        static (string[] Names, bool Cut) HeaderNameList(NameValueCollection headers)
        {
            string[] keys = headers.AllKeys ?? [];
            Array.Sort(keys, StringComparer.Ordinal);
            return keys.Length <= MaxHeaderNames ? (keys, false) : (keys[..MaxHeaderNames], true);
        }

        static bool Digits(string value)
        {
            if (string.IsNullOrEmpty(value))
            {
                return false;
            }

            foreach (char character in value)
            {
                if (character < '0' || character > '9')
                {
                    return false;
                }
            }

            return true;
        }
    }

    /// <summary>
    /// The capture <c>LLUDPServer.SendPacket</c> (687) is overridden to. <c>virtual</c>
    /// is what makes the seam possible; the override reads nothing of the base and
    /// touches no socket. The list is static because <c>LLUDPServer</c> has no
    /// parameterless constructor (372-374 opens a listener and measures the clock), so
    /// the instance is made without one and the scenarios run one at a time.
    /// </summary>
    sealed class Capture : LLUDPServer
    {
        static readonly List<Packet> Packets = [];

        /// <summary>
        /// Never called. <c>LLUDPServer</c> has no parameterless constructor — 372-374
        /// opens a listener and measures the clock twice — so the implicit one would not
        /// compile, and the instance is made without any constructor at all.
        /// </summary>
        Capture(
            IPAddress listenIP,
            uint port,
            int proxyPortOffset,
            Nini.Config.IConfigSource configSource,
            AgentCircuitManager circuitManager)
            : base(listenIP, port, proxyPortOffset, configSource, circuitManager)
        {
        }

        public static List<Packet> Sent => Packets;

        public static void Clear() => Packets.Clear();

        public override void SendPacket(
            LLUDPClient udpClient,
            Packet packet,
            ThrottleOutPacketType category,
            bool allowSplitting,
            UnackedPacketMethod method)
        {
            Packets.Add(packet);
        }
    }
}