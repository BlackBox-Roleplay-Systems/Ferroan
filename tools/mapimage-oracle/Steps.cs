// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

using System.Security.Cryptography;
using System.Text;
using System.Text.Json.Nodes;

// One HTTP exchange per step, like the estate oracle, with two differences
// that the map service needs:
//
// - A reply whose bytes equal one of the oracle's committed binary files
//   (the water JPEG, an input, a tile file of a recorded phase) is recorded as
//   a reference to that file instead of hex, so the document stays readable.
//   The reference always carries the SHA-256, and the file itself is compared
//   byte for byte when the fixtures are written or verified.
// - The wire quirk cases need a few response headers that the estate recorder
//   drops: Retry-After (the 503 path) and the CORS trio (the OPTIONS path).
//   Only those are recorded; Date and Server vary between runs.
//
// The port is a parameter of Send, not of the constructor: the run has two
// servers, the grid-off one on the port the xtask runner allocated and the
// grid-on one on a port probed here.
sealed class Steps : IDisposable
{
    static readonly string[] WatchedHeaders =
    [
        "Retry-After",
        "Access-Control-Allow-Origin",
        "Access-Control-Allow-Methods",
        "Access-Control-Allow-Headers",
    ];

    readonly HttpClient m_client = new(new SocketsHttpHandler { UseProxy = false }) { Timeout = TimeSpan.FromSeconds(20) };

    // SHA-256 of a committed fixture file to its name, filled by the cases
    // before the sends that can match, so a water or tile reply resolves to a
    // reference instead of duplicated bytes.
    readonly Dictionary<string, string> m_byHash = new();

    public void Learn(string name, byte[] bytes)
    {
        m_byHash[Convert.ToHexStringLower(SHA256.HashData(bytes))] = name;
    }

    public JsonObject Send(uint port, string label, string method, string target, string body = null, bool shard = false)
    {
        using var request = new HttpRequestMessage(new HttpMethod(method), "http://127.0.0.1:" + port + target);
        if (body != null)
            request.Content = new StringContent(body, Encoding.UTF8, "application/x-www-form-urlencoded");
        if (shard)
            request.Headers.TryAddWithoutValidation("X-SecondLife-Shard", "fixture");
        using var response = m_client.Send(request);
        byte[] reply = response.Content.ReadAsByteArrayAsync().GetAwaiter().GetResult();
        var step = new JsonObject
        {
            ["label"] = label,
            ["method"] = method,
            ["target"] = target,
            // The path the server actually sees: the client Uri collapses
            // literal dot segments and decodes some escapes, so the target
            // string and the wire path can differ. Ferroan replays the wire.
            ["wire"] = request.RequestUri.AbsolutePath,
            ["body"] = body,
            ["shard"] = shard,
            ["status"] = (int)response.StatusCode,
            ["contentType"] = response.Content.Headers.ContentType?.ToString() ?? "",
            ["reply"] = ReplyNode(reply),
        };
        var headers = new JsonObject();
        foreach (var header in response.Headers)
            if (WatchedHeaders.Contains(header.Key))
                headers[header.Key] = string.Join(", ", header.Value);
        if (headers.Count > 0)
            step["headers"] = headers;
        return step;
    }

    // A reply that equals a known file is a reference to it; anything else is
    // hex. The small replies (XML results, "Bad request.", the 9 zero bytes)
    // have no file, so they stay inline.
    public JsonNode ReplyNode(byte[] reply)
    {
        var hash = Convert.ToHexStringLower(SHA256.HashData(reply));
        if (m_byHash.TryGetValue(hash, out var name))
        {
            return new JsonObject
            {
                ["file"] = name,
                ["sha256"] = hash,
            };
        }
        return Convert.ToHexStringLower(reply);
    }

    public void Dispose() => m_client.Dispose();
}