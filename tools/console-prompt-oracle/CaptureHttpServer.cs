// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The web server the pinned console registers onto (Q804).
//
// `RemoteConsole.SetServer` (`RemoteConsole.cs` 179-191) adds four HTTP handlers
// and, per session, one poll handler. Robust's `BaseHttpServer` is what turns a
// `GenericHTTPMethod` into bytes on the wire: it calls the delegate with a
// `Hashtable` whose `body` is the raw request body (`BaseHttpServer.cs` 1777) and
// writes the delegate's `str_response_string`, `int_response_code` and
// `content_type` to the response. This captures the delegates and the poll
// arguments instead of binding a port, so the oracle calls the pin's own console
// code with the same request shape and records the same three reply fields.
// Nothing here reimplements a decision the pin makes: every byte recorded comes
// out of `RemoteConsole`, `ConsoleBase` or `CommandConsole`.

using System.Collections;
using System.Net;
using OpenMetaverse;
using OpenSim.Framework.Servers.HttpServer;

namespace Ferroan.ConsolePromptOracle;

/// One HTTP handler the console registered, by the path it was registered under.
sealed record CapturedHandler(string Path, GenericHTTPMethod Method);

/// One poll handler the console registered for a session, with the url
/// `HandleHttpStartSession` gave it (`/ReadResponses/<id>`) and the
/// `PollServiceEventArgs` Robust's request manager would call.
sealed record CapturedPoll(string Url, PollServiceEventArgs Args);

sealed class CaptureHttpServer : IHttpServer
{
    public readonly List<CapturedHandler> Handlers = new();
    public readonly List<CapturedPoll> Polls = new();
    public readonly List<string> RemovedPolls = new();

    /// The path a poll handler was registered under, or null when the console
    /// registered none for it.
    public CapturedPoll Poll(string url) => Polls.Find(p => p.Url == url);

    public bool IsPollRemoved(string url) => RemovedPolls.Contains(url);

    /// Calls the handler the console registered for `path` with the raw form body
    /// Robust would put in `request["body"]`, and returns its reply hashtable.
    ///
    /// The console client posts the trailing-slash spelling —
    /// `ConsoleClient.cs` 145, 192 and 260 — and Robust trims it before the
    /// lookup (`BaseHttpServer.cs` 704 `Util.TrimEndSlash(request.UriPath)`, and
    /// 573 for the poll handlers), while `SetServer` registers the bare path. The
    /// trim is the pin's, so the oracle trims the same way and records the path
    /// the client sent.
    public Hashtable Post(string path, string body)
    {
        string key = path.TrimEnd('/');
        CapturedHandler handler = Handlers.Find(h => h.Path == key);
        if (handler is null)
            throw new InvalidOperationException($"the console registered no handler for {path}");
        Hashtable request = new() { ["body"] = body };
        return handler.Method(request);
    }

    /// Runs the poll path Robust's request manager runs for a session: `HasEvents`
    /// decides, then `GetEvents` or `NoEvents` answers. Returns the reply
    /// hashtable, or null when the console removed the session's poll.
    public Hashtable PollResponses(string url, UUID session)
    {
        if (IsPollRemoved(url))
            return null;
        CapturedPoll poll = Poll(url);
        if (poll is null)
            throw new InvalidOperationException($"the console registered no poll for {url}");
        PollServiceEventArgs args = poll.Args;
        if (!args.HasEvents(UUID.Zero, session))
            return args.NoEvents(UUID.Zero, session);
        return args.GetEvents(UUID.Zero, session);
    }

    public bool AddHTTPHandler(string methodName, GenericHTTPMethod handler)
    {
        Handlers.Add(new CapturedHandler(methodName, handler));
        return true;
    }

    public bool AddPollServiceHTTPHandler(string uripath, PollServiceEventArgs args)
    {
        Polls.Add(new CapturedPoll(uripath, args));
        return true;
    }

    public bool AddPollServiceHTTPHandler(PollServiceEventArgs args)
    {
        Polls.Add(new CapturedPoll(args.Url, args));
        return true;
    }

    public bool AddPollServiceHTTPHandlerVarPath(PollServiceEventArgs args)
        => AddPollServiceHTTPHandler(args);

    public void RemovePollServiceHTTPHandler(string url, string path) => RemovedPolls.Add(path);

    public void RemovePollServiceHTTPHandler(string path) => RemovedPolls.Add(path);

    public bool AddLLSDHandler(string path, LLSDMethod handler) => true;

    public void AddGlobalMethodHandler(string key, SimpleStreamMethod sh) { }

    public void AddStreamHandler(IRequestHandler handler) { }

    public void AddSimpleStreamHandler(ISimpleStreamHandler handler, bool varPath = false) { }

    public bool AddXmlRPCHandler(string method, XmlRpcMethod handler) => true;

    public bool AddXmlRPCHandler(string method, XmlRpcMethod handler, bool keepAlive) => true;

    public void HandleXmlRpcRequests(OSHttpRequest request, OSHttpResponse response) => throw NotUsed();

    public void HandleXmlRpcRequests(
        OSHttpRequest request,
        OSHttpResponse response,
        Dictionary<string, XmlRpcMethod> rpcHandlers) => throw NotUsed();

    public bool AddJsonRPCHandler(string method, JsonRPCMethod handler) => true;

    public void AddWebSocketHandler(
        string servicepath,
        BaseHttpServer.WebSocketRequestDelegate handler) => throw NotUsed();

    public void RemoveWebSocketHandler(string servicepath) { }

    public XmlRpcMethod GetXmlRPCHandler(string method) => null;

    public bool SetDefaultLLSDHandler(DefaultLLSDMethod handler) => true;

    public void RemoveHTTPHandler(string httpMethod, string path) { }

    public bool RemoveLLSDHandler(string path, LLSDMethod handler) => true;

    public void RemoveStreamHandler(string httpMethod, string path) { }

    public void RemoveSimpleStreamHandler(string path) { }

    public void RemoveXmlRPCHandler(string method) { }

    public void RemoveJsonRPCHandler(string method) { }

    public string GetHTTP404() => string.Empty;

    public void AddIndexPHPMethodHandler(string key, SimpleStreamMethod sh) { }

    public void RemoveIndexPHPMethodHandler(string key) { }

    public SimpleStreamMethod TryGetIndexPHPMethodHandler(string key) => null;

    public void Start() { }

    public void Stop() { }

    public uint SSLPort => 0;

    public string SSLCommonName => string.Empty;

    public uint Port => 0;

    public bool UseSSL => false;

    public IPAddress ListenIPAddress { get; set; } = IPAddress.Loopback;

    public int DebugLevel { get; set; }

    private static NotSupportedException NotUsed()
        => new NotSupportedException("the console registers no handler this oracle does not capture");
}
