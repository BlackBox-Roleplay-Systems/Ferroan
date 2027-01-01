// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

using System.Collections;
using System.Collections.Specialized;
using System.Net;
using System.Reflection;
using System.Text;
using OpenMetaverse;
using OpenSim.Framework.Capabilities;
using OpenSim.Framework.Servers.HttpServer;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Region.OptionalModules.Materials;

namespace Ferroan.MaterialsCapOracle;

/// <summary>
/// A listener that never binds, so the pin's own <c>Caps</c> can hold the
/// handlers <c>MaterialsModule.OnRegisterCaps</c> (230-243) registers and the
/// oracle can find them by their minted path and call <c>Handle</c> on them.
/// <c>m_simpleStreamHandlers</c> is the table <c>BaseHttpServer</c> (106) fills
/// at 365 and reads at 1113, and the Q660 parcel oracle's <c>OracleServer</c>
/// reads it the same way.
/// </summary>
sealed class OracleServer : BaseHttpServer
{
    public OracleServer()
        : base(9000) { }

    public ISimpleStreamHandler Find(string path) =>
        m_simpleStreamHandlers.TryGetValue(path, out ISimpleStreamHandler handler) ? handler : null;
}

/// <summary>
/// Enough of <see cref="IOSHttpRequest"/> for the two handlers the materials cap
/// answers: <c>RenderMaterialsGetCap</c> (750-782) reads nothing at all, and
/// <c>RenderMaterialsPostCap</c> (473-551) reads <c>HttpMethod</c> through
/// <c>preprocess</c> (247) and <c>InputStream</c> at 478. The rest of the
/// interface exists because the interface has it, as the Q716 estate oracle's
/// <c>CapRequest</c> carries.
/// </summary>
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
    public string ContentType { get; } = "application/llsd+xml";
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
    public string UserAgent { get; } = "materials-cap-oracle";
    public double ArrivalTS => 0;
}

/// <summary>
/// Enough of <see cref="IOSHttpResponse"/> for a handler that names no content
/// type. Both flags record whether the handler wrote the member at all, so the
/// fixture can say the status and the content type it records are the layer's
/// and not the handler's: <c>OSHttpServer/HttpResponse.cs</c> initialises the
/// status to OK (40, 57) and its <c>GetHeaders</c> (262) emits
/// <c>Content-Type: {m_contentType ?? DefaultContentType}</c>.
/// </summary>
sealed class CapResponse : IOSHttpResponse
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
/// The pin's <see cref="MaterialsModule"/> on the pin's own cap registration,
/// with no scene attached.
/// </summary>
/// <remarks>
/// <c>MaterialsModule</c> is a plain class (47) with no constructor of its own,
/// and neither handler the older-materials cap answers needs a scene:
/// <c>RenderMaterialsGetCap</c> (750) takes no agent id and never reads its
/// request, and <c>RenderMaterialsPostCap</c> (473) reads the request, the
/// module's own <c>m_Materials</c> and its two public static zip helpers.
/// <c>AddRegion</c> (91-102) is therefore not run — it is the call that puts a
/// scene on the module — and <c>OnRegisterCaps</c> (230) is invoked directly
/// through reflection, which is what the scene's <c>EventManager</c> would have
/// invoked. The one member of the module that does need a scene is
/// <c>RenderMaterialsPutCap</c> (553), which reaches <c>m_scene</c> at 595; the
/// oracle drives only the part of it that runs before that, and says so.
/// </remarks>
sealed class Rig
{
    private readonly OracleServer m_server = new();
    private readonly OpenSim.Framework.Capabilities.Caps m_caps;

    public Rig(UUID agent, string capsPath = "/CAPS/q923oracle/")
    {
        Module = new MaterialsModule();
        m_caps = new OpenSim.Framework.Capabilities.Caps(
            m_server, "127.0.0.1", 9000, capsPath, agent, "Q923Oracle");
        OnRegisterCaps.Invoke(Module, new object[] { agent, m_caps });
    }

    public MaterialsModule Module { get; }

    /// <summary>
    /// <c>MaterialsModule.OnRegisterCaps</c> (230-243), which is private and is
    /// the module's own <c>EventManager.OnRegisterCaps</c> subscription.
    /// </summary>
    private static readonly MethodInfo OnRegisterCaps =
        typeof(MaterialsModule).GetMethod(
            "OnRegisterCaps", BindingFlags.NonPublic | BindingFlags.Instance)
        ?? throw new InvalidOperationException("MaterialsModule has no OnRegisterCaps");

    /// <summary>
    /// <c>GetPutEmptyResponseBytes</c> (68), the private static constant the
    /// module holds. It is read from the pinned assembly rather than transcribed,
    /// as the other cap oracles read <c>DefaultContentType</c>.
    /// </summary>
    internal static readonly FieldInfo EmptyResponse =
        typeof(MaterialsModule).GetField(
            "GetPutEmptyResponseBytes", BindingFlags.NonPublic | BindingFlags.Static)
        ?? throw new InvalidOperationException("MaterialsModule has no GetPutEmptyResponseBytes");

    /// <summary>
    /// The handler the pin registered for one cap name, by its minted path.
    /// <c>UUID.Random()</c> mints the path at 233 and 239, so no two runs agree
    /// and the literal is never recorded. <c>GetCapsLocalPaths</c>
    /// (<c>CapsHandlers.cs</c> 216) is the table the seed answers from.
    /// </summary>
    public ISimpleStreamHandler Handler(string capName)
    {
        Dictionary<string, string> paths = m_caps.CapsHandlers.GetCapsLocalPaths();
        return paths.TryGetValue(capName, out string path) ? m_server.Find(path) : null;
    }

    public OpenSim.Framework.Capabilities.Caps Caps => m_caps;
}