// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The pieces the Q762 recording is built from, each one the pin's own code or a
// documented stand-in for it.
//
// The pin's own code: LLClientView and its packet dispatch (the (366) in),
// TestLLUDPServer (the (367)s out), BunchOfCaps.GroupMemberData (the cap),
// ScenePresence and SceneGraph (the presence the cap reads), the packet and LLSD
// classes of OpenMetaverse, and GroupMembersData/GroupRolesData (GroupData.cs
// 99-119), the two row types the pin moves.
//
// The stand-ins: the scene shell, the groups module the two paths ask, the
// client the presence answers through, and the HTTP request and response the cap
// is handed. Each is written beside the pin line that makes it safe, and each
// records what it was asked so a case that reached a member it did not mean to
// fails rather than answering quietly.

using System.Collections;
using System.Collections.Specialized;
using System.Net;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text;
using System.Web;
using Nini.Config;
using OpenMetaverse;
using OpenMetaverse.Packets;
using OpenMetaverse.StructuredData;
using OpenSim.Framework;
using OpenSim.Framework.Servers.HttpServer;
using OpenSim.Region.ClientStack.LindenCaps;
using OpenSim.Region.ClientStack.LindenUDP;
using OpenSim.Region.Framework.Interfaces;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Services.Interfaces;

namespace Ferroan.GroupMembersOracle;

/// <summary>
/// A <see cref="Scene"/> over a bare <see cref="RegionInfo"/>, as
/// `experience-caps-oracle` builds one: the cap handler reads
/// `RequestModuleInterface&lt;IGroupsModule&gt;` (2180) and
/// `TryGetScenePresence` (2184), and needs no terrain, no store and no listener
/// behind either.
/// </summary>
sealed class FixtureScene(RegionInfo info, IConfigSource config) : Scene(info)
{
    protected override IConfigSource GetConfig() => config;
}

/// <summary>
/// An <see cref="IClientAPI"/> that answers the members the cap's group path
/// touches: `AgentId`, which the handler does not read but the presence carries,
/// and `ActiveGroupId` (2210), the zero-group fallback. Everything else throws,
/// so a case that reached one is a failed run and not a recorded answer.
///
/// A property accessor arrives under its getter's name, not the property's:
/// `DispatchProxy.Invoke` is handed the `MethodInfo` of `get_ActiveGroupId` for
/// `client.ActiveGroupId`. The pin's own test double cannot stand in —
/// `TestClient.ActiveGroupId` answers a field no case here sets.
/// </summary>
public class ClientProxy : DispatchProxy
{
    private UUID m_agent;
    private UUID m_activeGroup;

    public static T For<T>(UUID agent, UUID activeGroup)
        where T : class
    {
        T proxy = Create<T, ClientProxy>();
        ((ClientProxy)(object)proxy).m_agent = agent;
        ((ClientProxy)(object)proxy).m_activeGroup = activeGroup;
        return proxy;
    }

    protected override object Invoke(MethodInfo method, object[] args)
    {
        if (method.Name == "get_AgentId" || method.Name == nameof(IClientAPI.AgentId))
        {
            return m_agent;
        }
        if (method.Name == "get_ActiveGroupId" || method.Name == nameof(IClientAPI.ActiveGroupId))
        {
            return m_activeGroup;
        }
        throw new NotSupportedException("IClientAPI." + method.Name);
    }
}

/// <summary>
/// The groups module both paths ask, and the record of every call either made.
///
/// It is a stand-in for `GroupsModule` over a real `GroupsService`, and the
/// reason is that neither path under test reads the service: the (367) handler
/// calls `GroupMembersRequest` and nothing else (LLClientView.cs 11948), and the
/// cap calls `GroupRoleDataRequest` and `GroupMembersRequest` (2215, 2219). What
/// the service answers those two from is recorded by `tools/groups-oracle`
/// against the pin's own SQLite plugin and is not this row's question; this
/// row's question is what the pin *does* with the rows it is handed. Every other
/// member of the thirty-four answers `default` and records its name, so a case
/// that reached one says so in the fixture instead of throwing where the run
/// could not finish the remaining cases.
/// </summary>
sealed class StubGroups : IGroupsModule
{
    public List<GroupMembersData> Members = [];
    public List<GroupRolesData> Roles = [];
    public List<GroupRoleMembersData> RoleMembers = [];
    public bool MembersNull = false;
    public bool RolesNull = false;
    public readonly List<string> Calls = [];

#pragma warning disable 0067
    // `IGroupsModule` declares it and neither door raises it, so the stub carries
    // the member and nothing subscribes.
    public event NewGroupNotice OnNewGroupNotice;
#pragma warning restore 0067

    public List<GroupMembersData> GroupMembersRequest(IClientAPI remoteClient, UUID groupID)
    {
        Calls.Add("GroupMembersRequest:" + groupID);
        return MembersNull ? null : Members;
    }

    public List<GroupRolesData> GroupRoleDataRequest(IClientAPI remoteClient, UUID groupID)
    {
        Calls.Add("GroupRoleDataRequest:" + groupID);
        return RolesNull ? null : Roles;
    }

    public List<GroupRolesData> GroupRoleDataRequest(UUID agentID, UUID groupID)
    {
        Calls.Add("GroupRoleDataRequest(byId):" + groupID);
        return RolesNull ? null : Roles;
    }

    /// The third read door, seeded like the other two: (373)'s handler
    /// (LLClientView.cs 12024-12068) calls nothing but this, cuts what it is
    /// handed into blocks of 32 (12039-12040) and sends `TotalPairs` as the
    /// **whole** list's length in every packet (12049). It answers no `null` the
    /// way `Members` and `Roles` do: 12034 reads `mappings.Count` with no test
    /// before it, so a null would throw inside the job engine and the case would
    /// record nothing at all. The pin's own module never answers null here either
    /// — `GroupsService._GetGroupRoleMembers` (1099-1136) returns a list it built
    /// — so no case of this row asks for one.
    public List<GroupRoleMembersData> GroupRoleMembersRequest(IClientAPI remoteClient, UUID groupID)
    {
        Calls.Add("GroupRoleMembersRequest:" + groupID);
        return RoleMembers;
    }

    public List<string> TakeCalls()
    {
        List<string> calls = [.. Calls];
        Calls.Clear();
        return calls;
    }

    public UUID CreateGroup(
        IClientAPI remoteClient, string name, string charter, bool showInList, UUID insigniaID,
        int membershipFee, bool openEnrollment, bool allowPublish, bool maturePublish)
        => Record<UUID>("CreateGroup");

    public GroupRecord GetGroupRecord(string name) => Record<GroupRecord>("GetGroupRecord(name)");
    public GroupRecord GetGroupRecord(UUID GroupID) => Record<GroupRecord>("GetGroupRecord(id)");
    public void ActivateGroup(IClientAPI remoteClient, UUID groupID) => Record("ActivateGroup");
    public List<GroupTitlesData> GroupTitlesRequest(IClientAPI remoteClient, UUID groupID)
        => Record<List<GroupTitlesData>>("GroupTitlesRequest");
    public GroupProfileData GroupProfileRequest(IClientAPI remoteClient, UUID groupID)
        => Record<GroupProfileData>("GroupProfileRequest");
    public GroupMembershipData[] GetMembershipData(UUID UserID)
        => Record<GroupMembershipData[]>("GetMembershipData(one)");
    public GroupMembershipData GetMembershipData(UUID GroupID, UUID UserID)
        => Record<GroupMembershipData>("GetMembershipData(two)");
    public GroupMembershipData GetActiveMembershipData(UUID UserID)
        => Record<GroupMembershipData>("GetActiveMembershipData");
    public void UpdateGroupInfo(
        IClientAPI remoteClient, UUID groupID, string charter, bool showInList, UUID insigniaID,
        int membershipFee, bool openEnrollment, bool allowPublish, bool maturePublish)
        => Record("UpdateGroupInfo");
    public void SetGroupAcceptNotices(
        IClientAPI remoteClient, UUID groupID, bool acceptNotices, bool listInProfile)
        => Record("SetGroupAcceptNotices");
    public void GroupTitleUpdate(IClientAPI remoteClient, UUID GroupID, UUID TitleRoleID)
        => Record("GroupTitleUpdate");
    public GroupNoticeData[] GroupNoticesListRequest(IClientAPI remoteClient, UUID GroupID)
        => Record<GroupNoticeData[]>("GroupNoticesListRequest");
    public string GetGroupTitle(UUID avatarID) => Record<string>("GetGroupTitle");
    public void GroupRoleUpdate(
        IClientAPI remoteClient, UUID GroupID, UUID RoleID, string name, string description,
        string title, ulong powers, byte updateType)
        => Record("GroupRoleUpdate");
    public void GroupRoleChanges(
        IClientAPI remoteClient, UUID GroupID, UUID RoleID, UUID MemberID, uint changes)
        => Record("GroupRoleChanges");
    public void GroupNoticeRequest(IClientAPI remoteClient, UUID groupNoticeID)
        => Record("GroupNoticeRequest");
    public GridInstantMessage CreateGroupNoticeIM(UUID agentID, UUID groupNoticeID, byte dialog)
        => Record<GridInstantMessage>("CreateGroupNoticeIM");
    public void SendAgentGroupDataUpdate(IClientAPI remoteClient) => Record("SendAgentGroupDataUpdate");
    public void JoinGroupRequest(IClientAPI remoteClient, UUID GroupID) => Record("JoinGroupRequest");
    public void LeaveGroupRequest(IClientAPI remoteClient, UUID GroupID) => Record("LeaveGroupRequest");
    public void EjectGroupMemberRequest(IClientAPI remoteClient, UUID GroupID, UUID EjecteeID)
        => Record("EjectGroupMemberRequest");
    public bool EjectGroupMember(IClientAPI remoteClient, UUID agentID, UUID GroupID, UUID EjecteeID)
        => Record<bool>("EjectGroupMember");
    public void InviteGroupRequest(IClientAPI remoteClient, UUID GroupID, UUID InviteeID, UUID RoleID)
        => Record("InviteGroupRequest");
    public bool InviteGroup(IClientAPI remoteClient, UUID agentID, UUID GroupID, UUID InviteeID, UUID RoleID)
        => Record<bool>("InviteGroup");
    public void NotifyChange(UUID GroupID) => Record("NotifyChange");
    public ulong GetFullGroupPowers(UUID agentID, UUID groupID) => Record<ulong>("GetFullGroupPowers");
    public List<DirGroupsReplyData> FindGroups(IClientAPI remoteClient, string query)
        => Record<List<DirGroupsReplyData>>("FindGroups");

    private T Record<T>(string name)
    {
        Calls.Add(name);
        return default;
    }

    private void Record(string name) => Calls.Add(name);
}

/// <summary>
/// Enough of <see cref="IOSHttpRequest"/> for the cap's one POST, and the one
/// piece of the real request the handler depends on: `OSHttpRequest`'s `Query`
/// and `QueryFlags` are built lazily by the private `BuildQueryHashtable`
/// (115-131, 278-294). `GroupMemberData` reads no query key — it takes the whole
/// request from `InputStream` (2196) — but a fake that left `Query` null would
/// differ from the pin if it ever did, so the routing is replicated here over the
/// runtime's own `ParseQueryString`, the same call the pin's server makes.
/// </summary>
sealed class Request : IOSHttpRequest
{
    private readonly byte[] m_body;

    public Request(string method, string path, string query, byte[] body)
    {
        HttpMethod = method;
        RawUrl = query.Length == 0 ? path : path + "?" + query;
        UriPath = path;
        Url = new Uri("http://127.0.0.1:9000" + RawUrl);
        RemoteIPEndPoint = new IPEndPoint(IPAddress.Loopback, 9);
        m_body = body;
        InputStream = body is null ? Stream.Null : new MemoryStream(body, writable: false);
        NameValueCollection parsed = HttpUtility.ParseQueryString(query);
        QueryString = parsed;
        var table = new Hashtable();
        for (int i = 0; i < parsed.Count; ++i)
        {
            string name = parsed.GetKey(i);
            if (!string.IsNullOrEmpty(name))
            {
                table[name] = parsed[i];
            }
            else
            {
                QueryFlags.Add(parsed[i]);
            }
        }
        Query = table;
    }

    public string[] AcceptTypes { get; } = [];
    public Encoding ContentEncoding { get; } = Encoding.UTF8;
    public long ContentLength => m_body?.Length ?? 0;
    public long ContentLength64 => m_body?.Length ?? 0;
    public string ContentType { get; } = "text/xml";
    public bool HasEntityBody => m_body is { Length: > 0 };
    public NameValueCollection Headers { get; } = new();
    public string HttpMethod { get; }

    /// <summary>
    /// The stream the handler deserializes (2196). A row that means to reach the
    /// 400 carries bytes that are not LLSD XML; a row that means to reach the
    /// break path carries an LLSD map, and the two are told apart by
    /// `DeserializeLLSDXml` and nothing else.
    /// </summary>
    public Stream InputStream { get; }
    public bool IsSecured => false;
    public bool KeepAlive => false;
    public NameValueCollection QueryString { get; }
    public Hashtable Query { get; }
    public HashSet<string> QueryFlags { get; } = new();
    public Dictionary<string, string> QueryAsDictionary { get; } = new();
    public string RawUrl { get; }
    public IPEndPoint RemoteIPEndPoint { get; }
    public IPEndPoint LocalIPEndPoint { get; } = new(IPAddress.Loopback, 9000);
    public Uri Url { get; }
    public string UriPath { get; }
    public string UserAgent { get; } = "group-members-oracle";
    public double ArrivalTS => 0;
}

/// <summary>
/// Enough of <see cref="IOSHttpResponse"/> for a handler that sets the status,
/// the raw buffer and nothing else. Both flags record whether the handler wrote
/// the member at all, because `GroupMemberData` never sets a content type on any
/// of its four answers (2171, 2200, 2306, 2320): the layer's
/// `DefaultContentType` is what goes out, and a fixture that invented one would
/// record a header the pin does not send.
/// </summary>
sealed class Response : IOSHttpResponse
{
    private int m_status = 200;
    private string m_contentType;

    public bool StatusSet { get; private set; }
    public bool ContentTypeSet { get; private set; }

    public string ContentType
    {
        get => m_contentType;
        set
        {
            m_contentType = value;
            ContentTypeSet = true;
        }
    }

    public long ContentLength { get; set; }
    public long ContentLength64 { get; set; }
    public Encoding ContentEncoding { get; set; } = Encoding.UTF8;
    public bool KeepAlive { get; set; }
    public int KeepAliveTimeout { get; set; }
    public Stream OutputStream { get; } = new MemoryStream();
    public string ProtocolVersion { get; set; } = "HTTP/1.1";
    public int Priority { get; set; }
    public byte[] RawBuffer { get; set; }
    public int RawBufferStart { get; set; }
    public int RawBufferLen { get; set; }
    public Stream Body { get; } = new MemoryStream();
    public bool SendChunked { get; set; }

    public int StatusCode
    {
        get => m_status;
        set
        {
            m_status = value;
            StatusSet = true;
        }
    }

    public string StatusDescription { get; set; }
    public double RequestTS { get; }

    public void Redirect(string url, HttpStatusCode redirStatusCode = HttpStatusCode.Redirect) =>
        throw new NotSupportedException();

    public void AddHeader(string key, string value) => throw new NotSupportedException();
}

/// <summary>
/// The scene, presence and cap-instance wiring the two recorders share.
/// </summary>
static class Harness
{
    /// <summary>
    /// `OSHttpServer.HttpResponse.DefaultContentType` (10), read out of the
    /// pinned assembly rather than transcribed, as `experience-caps-oracle` does.
    /// </summary>
    public static readonly FieldInfo DefaultContentTypeField =
        typeof(OSHttpServer.HttpResponse)
            .GetField("DefaultContentType", BindingFlags.NonPublic | BindingFlags.Static)
        ?? throw new InvalidOperationException("OSHttpServer.HttpResponse has no DefaultContentType");

    private static readonly FieldInfo SceneGraphField =
        typeof(Scene).GetField("m_sceneGraph", BindingFlags.NonPublic | BindingFlags.Instance)
        ?? throw new InvalidOperationException("Scene has no m_sceneGraph");

    private static readonly FieldInfo PresenceMapField =
        typeof(SceneGraph).GetField("m_scenePresenceMap", BindingFlags.NonPublic | BindingFlags.Instance)
        ?? throw new InvalidOperationException("SceneGraph has no m_scenePresenceMap");

    private static readonly FieldInfo CapsSceneField = typeof(BunchOfCaps)
        .GetField("m_Scene", BindingFlags.NonPublic | BindingFlags.Instance)
        ?? throw new InvalidOperationException("BunchOfCaps has no m_Scene");

    private static readonly FieldInfo CapsAgentField = typeof(BunchOfCaps)
        .GetField("m_AgentID", BindingFlags.NonPublic | BindingFlags.Instance)
        ?? throw new InvalidOperationException("BunchOfCaps has no m_AgentID");

    private static readonly PropertyInfo IsDeletedProperty = typeof(EntityBase)
        .GetProperty("IsDeleted", BindingFlags.Public | BindingFlags.Instance)
        ?? throw new InvalidOperationException("EntityBase has no IsDeleted");

    public static FixtureScene NewScene()
    {
        var info = new RegionInfo { RegionName = "Fixture" };
        var config = new IniConfigSource();
        config.AddConfig("Startup");
        return new FixtureScene(info, config);
    }

    /// <summary>
    /// The pin's cap object with the two fields `GroupMemberData` reads and
    /// nothing else set (93-94, 2180, 2184, 2210, 2298).
    ///
    /// The constructor is not run, and the reason is that it cannot be: it reads
    /// `Scene.AssetService` (141), `SceneGraph.GetControllingClient` (159) and
    /// three module interfaces, and then calls `RegisterHandlers()` (161), which
    /// registers every cap of the class and needs a `Caps` host and a
    /// `BunchOfCapsConfigOptions` this row has no use for. The method under test
    /// touches `m_Scene`, `m_AgentID` and its two arguments and no third field,
    /// so an instance carrying those two is the same object as far as this row
    /// goes. The fields are written by reflection because both are private, and
    /// the assertion below is that each write took, so a renamed field fails the
    /// run instead of recording a null-scene answer.
    /// </summary>
    public static BunchOfCaps NewCaps(FixtureScene scene, UUID agent)
    {
        var caps = (BunchOfCaps)RuntimeHelpers.GetUninitializedObject(typeof(BunchOfCaps));
        CapsSceneField.SetValue(caps, scene);
        CapsAgentField.SetValue(caps, agent);
        if (!ReferenceEquals(CapsSceneField.GetValue(caps), scene))
            throw new InvalidOperationException("the scene field did not take");
        if (!Equals(CapsAgentField.GetValue(caps), agent))
            throw new InvalidOperationException("the agent field did not take");
        return caps;
    }

    /// <summary>
    /// Puts a presence in the scene's map so `SceneGraph.GetScenePresence`
    /// 995-1008 — a plain `TryGetValue` under a read lock, which
    /// `Scene.TryGetScenePresence` delegates to — hands back one whose
    /// `ControllingClient` answers the case's active group. The cap reads four
    /// flags off it (2185, 2188) and one client member (2210); every other member
    /// the uninitialised instance leaves at its default is one the path does not
    /// read, which is what makes the uninitialised instance safe here and what
    /// `experience-caps-oracle`'s `AddPresence` records the same way.
    /// </summary>
    public static ScenePresence AddPresence(
        Scene scene, UUID agent, UUID activeGroup, bool child = false, bool deleted = false,
        bool inTransit = false, bool inLocalTransit = false)
    {
        var presence = (ScenePresence)RuntimeHelpers.GetUninitializedObject(typeof(ScenePresence));
        presence.ControllingClient = ClientProxy.For<IClientAPI>(agent, activeGroup);
        presence.IsChildAgent = child;
        presence.IsInTransit = inTransit;
        presence.IsInLocalTransit = inLocalTransit;
        IsDeletedProperty.SetValue(presence, deleted);
        var graph = SceneGraphField.GetValue(scene)
            ?? throw new InvalidOperationException("the scene holds no scene graph");
        var map = PresenceMapField.GetValue(graph) as Dictionary<UUID, ScenePresence>
            ?? throw new InvalidOperationException("the scene graph holds no presence map");
        map[agent] = presence;
        return presence;
    }

    /// <summary>
    /// The datagram the pin's send path would put on the wire for `packet`, and
    /// the only form of the (367) recording a decoder can read.
    ///
    /// `Packet.ToBytes()` sets the zerocoded flag and leaves the body alone, so
    /// what it returns is not a datagram yet. `SendPacketData` (763-835) reads
    /// that flag, calls the pin's own `LLUDPServer.ZeroEncode` (711-750), keeps
    /// the coded form only while `testlen &lt;= dataLength` (777-782) and clears the
    /// flag when the coded form came out longer (783-784). The two branches below
    /// are those two steps, taken from `presence-module-oracle`'s `Wire` (645-658),
    /// which is the same derivation the (322) and (323) recordings were made with.
    ///
    /// `dest` is twice the source because `ZeroEncode` writes a two-byte escape
    /// for each isolated zero and never shrinks anything. The flag is cleared on a
    /// copy and not on what `ToBytes` returned, which may be a pooled buffer.
    /// </summary>
    public static string Wire(Packet packet)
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
}