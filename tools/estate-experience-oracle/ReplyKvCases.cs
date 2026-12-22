// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The connector's own parse acceptance over hand-made key-value replies
// (Q642, P5.53). The pinned ExperienceServicesConnector answers a loopback
// server that replies with one fixed document per case instead of forwarding
// to the service, so the replies the pinned service cannot produce reach the
// seven methods' own reads at ExperienceServicesConnector.cs 317-519 and
// their answers are recorded:
//
//   335, 448, 506  the ordinal `== "success"` compare, which is not
//                  `doSimplePost`'s lowercased one at 163 and trims nothing;
//   337            `ContainsKey("value")`, so a `success` with no `value`
//                  key falls through to the null at 346;
//   452, 510       `int.Parse` of the `count`, which throws
//                  `FormatException` on a text that is not an integer and
//                  `OverflowException` past the Int32 range;
//   480-482        `GetKeys` taking every value of the reply, on no key name
//                  and testing no `result`;
//   373, 402, 428  the writes' `error` when the reply has no `result` key;
//   328, 361, 389, 415, 441, 475, 499  the empty reply, which each method's
//                  own `reply != string.Empty` test answers with its
//                  fallback rather than with a parse.
//
// None of these is observable through the pinned service, which writes a
// lower-case `success`, an integer `count` and only `key_i` fields, so all of
// them are pinned here against the connector's own answers. No store is
// involved and no service starts, so this mode needs no
// FERROAN_EXPERIENCE_ADO_MYSQL. It is a second capture and not more cases in
// `replies.json`, for the reason ConnectorKvCases.cs gives.

using System.Net;
using System.Text;
using System.Text.Json.Nodes;
using OpenMetaverse;
using OpenSim.Framework.Servers.HttpServer;
using OpenSim.Services.Connectors;

static class ReplyKvCases
{
    // The same ids as ConnectorCases, ConnectorKvCases and ReplyCases.
    const string First = "66666666-6666-4666-8666-666666666666";

    /// <summary>
    /// A loopback `/experience` handler that answers every call with the one
    /// document the run set, and keeps the form it was posted.
    /// </summary>
    sealed class KvCanned : BaseStreamHandler
    {
        readonly List<string> m_posts = new();
        byte[] m_reply = [];

        public KvCanned()
            : base("POST", "/experience")
        {
        }

        public void Set(string document)
        {
            byte[] reply = Encoding.UTF8.GetBytes(document);
            lock (m_posts)
            {
                m_posts.Clear();
                m_reply = reply;
            }
        }

        protected override byte[] ProcessRequest(string path, Stream requestData,
                IOSHttpRequest httpRequest, IOSHttpResponse httpResponse)
        {
            string body = new StreamReader(requestData).ReadToEnd();
            byte[] reply;
            lock (m_posts)
            {
                m_posts.Add(body);
                reply = m_reply;
            }
            return reply;
        }

        /// <summary>
        /// The one form the connector posted and the bytes this handler
        /// answered it with, so the fixture keeps what went over the wire
        /// rather than a re-encoding of the document.
        /// </summary>
        public (string Form, byte[] Reply) Take()
        {
            lock (m_posts)
            {
                if (m_posts.Count != 1)
                    throw new InvalidOperationException("the connector posted "
                            + m_posts.Count + " forms");
                return (m_posts[0], m_reply);
            }
        }
    }

    public static int Run(string action, string pin, uint port, string path)
    {
        var server = new BaseHttpServer(port) { ListenIPAddress = IPAddress.Loopback };
        var canned = new KvCanned();
        server.AddStreamHandler(canned);
        server.Start(false, false);
        try
        {
            var connector = new ExperienceServicesConnector($"http://127.0.0.1:{port}");
            var cases = new JsonArray();

            void Case(string label, string call, JsonObject input, string document, Func<object> invoke)
            {
                canned.Set(document);
                JsonNode result;
                bool threw = false;
                string threwType = "";
                try
                {
                    result = Serialize(invoke());
                }
                catch (Exception e)
                {
                    threw = true;
                    threwType = e.GetType().Name;
                    result = null;
                }
                (string form, byte[] reply) = canned.Take();
                cases.Add(new JsonObject
                {
                    ["label"] = label,
                    ["call"] = call,
                    ["input"] = input,
                    ["form"] = form,
                    ["reply"] = Convert.ToHexStringLower(reply),
                    ["result"] = result,
                    ["threw"] = threw,
                    ["threw_type"] = threwType,
                });
            }

            UUID experience = UUID.Parse(First);

            // `GetKeyValue` (317-347): the value under the ordinal `success`,
            // and the null every other reply answers.
            Case("get success plain", "getkeyvalue", Key("alpha"),
                Doc(("result", "success"), ("value", "one")),
                () => connector.GetKeyValue(experience, "alpha"));
            Case("get success upper", "getkeyvalue", Key("alpha"),
                Doc(("result", "Success"), ("value", "one")),
                () => connector.GetKeyValue(experience, "alpha"));
            Case("get success padded", "getkeyvalue", Key("alpha"),
                Doc(("result", " success "), ("value", "one")),
                () => connector.GetKeyValue(experience, "alpha"));
            Case("get success no value", "getkeyvalue", Key("alpha"),
                Doc(("result", "success")),
                () => connector.GetKeyValue(experience, "alpha"));
            Case("get missing text", "getkeyvalue", Key("alpha"),
                Doc(("result", "missing")),
                () => connector.GetKeyValue(experience, "alpha"));
            Case("get failure document", "getkeyvalue", Key("alpha"),
                Doc(("result", "Failure")),
                () => connector.GetKeyValue(experience, "alpha"));
            Case("get empty reply", "getkeyvalue", Key("alpha"),
                "",
                () => connector.GetKeyValue(experience, "alpha"));

            // The three writes (349-429): the service's own result text when
            // the reply has a `result` key, the `error` of 373, 402 and 428
            // when it has not, and the empty reply's own fallback.
            Case("create success text", "createkeyvalue", Value("alpha", "one"),
                Doc(("result", "success")),
                () => connector.CreateKeyValue(experience, "alpha", "one"));
            Case("create exists text", "createkeyvalue", Value("alpha", "two"),
                Doc(("result", "exists")),
                () => connector.CreateKeyValue(experience, "alpha", "two"));
            Case("create failure text", "createkeyvalue", Value("alpha", "one"),
                Doc(("result", "Failure")),
                () => connector.CreateKeyValue(experience, "alpha", "one"));
            Case("create no result", "createkeyvalue", Value("alpha", "one"),
                Doc(("value", "one")),
                () => connector.CreateKeyValue(experience, "alpha", "one"));
            Case("create empty document", "createkeyvalue", Value("alpha", "one"),
                "<?xml version=\"1.0\"?><ServerResponse />",
                () => connector.CreateKeyValue(experience, "alpha", "one"));
            Case("create empty reply", "createkeyvalue", Value("alpha", "one"),
                "",
                () => connector.CreateKeyValue(experience, "alpha", "one"));
            // The empty `result` element is a key the reply carries — the
            // reader's `IsEmptyElement` arm at ServerUtils.cs 470-473 stores
            // the empty text for it — so the write answers that text and not
            // the `error` fallback of 428.
            Case("delete empty result", "deletekey", Key("alpha"),
                "<?xml version=\"1.0\"?><ServerResponse><result /></ServerResponse>",
                () => connector.DeleteKey(experience, "alpha"));
            // The two `UPDATE` forms differ only in `CHECK`: 385 writes
            // `ORIGINAL` either way, and an empty value goes out as the bare
            // key with no `=` (ServerUtils.cs 398-410).
            Case("update check off", "updatekeyvalue", Update("alpha", "two", false, ""),
                Doc(("result", "success")),
                () => connector.UpdateKeyValue(experience, "alpha", "two", false, ""));
            Case("update check on empty original", "updatekeyvalue", Update("alpha", "two", true, ""),
                Doc(("result", "mismatch")),
                () => connector.UpdateKeyValue(experience, "alpha", "two", true, ""));
            // 385 blanks ORIGINAL when the check is off, and the two cases
            // above cannot tell that apart from forwarding the argument: both
            // pass an empty one, so the pin posts the bare key whatever it does
            // with the parameter. This one passes a stale original with the
            // check off, so its recorded form settles the reading.
            Case("update check off stale original", "updatekeyvalue",
                Update("alpha", "two", false, "stale"),
                Doc(("result", "success")),
                () => connector.UpdateKeyValue(experience, "alpha", "two", false, "stale"));

            // `GetKeyCount` (431-460) and `GetSize` (489-518): the number
            // under the ordinal `success`, `int.Parse`d, and 0 for every other
            // reply, for a `success` with no `count`, and for an empty one.
            Case("count success", "getkeycount", Experience(),
                Doc(("result", "success"), ("count", "3")),
                () => connector.GetKeyCount(experience));
            Case("count success upper", "getkeycount", Experience(),
                Doc(("result", "Success"), ("count", "3")),
                () => connector.GetKeyCount(experience));
            Case("count success no count", "getkeycount", Experience(),
                Doc(("result", "success")),
                () => connector.GetKeyCount(experience));
            Case("count text", "getkeycount", Experience(),
                Doc(("result", "success"), ("count", "three")),
                () => connector.GetKeyCount(experience));
            Case("count grouped", "getkeycount", Experience(),
                Doc(("result", "success"), ("count", "1,024")),
                () => connector.GetKeyCount(experience));
            Case("count past int", "getkeycount", Experience(),
                Doc(("result", "success"), ("count", "99999999999")),
                () => connector.GetKeyCount(experience));
            Case("count signed", "getkeycount", Experience(),
                Doc(("result", "success"), ("count", "+7")),
                () => connector.GetKeyCount(experience));
            Case("count padded", "getkeycount", Experience(),
                Doc(("result", "success"), ("count", " 7 ")),
                () => connector.GetKeyCount(experience));
            Case("count empty reply", "getkeycount", Experience(),
                "",
                () => connector.GetKeyCount(experience));
            Case("size success", "getsize", Experience(),
                Doc(("result", "success"), ("count", "30")),
                () => connector.GetSize(experience));

            // `GetKeys` (462-487): every value of the reply, in order, on no
            // key name. The failure document is the one element, and a reply
            // carrying both a `result` and a key answers both.
            Case("keys two", "getkeys", Window(0, 10),
                Doc(("key_0", "alpha"), ("key_1", "beta")),
                () => connector.GetKeys(experience, 0, 10));
            Case("keys with result", "getkeys", Window(0, 10),
                Doc(("result", "Failure"), ("key_0", "alpha")),
                () => connector.GetKeys(experience, 0, 10));
            Case("keys failure document", "getkeys", Window(0, 10),
                Doc(("result", "Failure")),
                () => connector.GetKeys(experience, 0, 10));
            Case("keys a list value", "getkeys", Window(0, 10),
                "<?xml version=\"1.0\"?><ServerResponse>"
                + "<key_0 type=\"List\"><a>x</a></key_0></ServerResponse>",
                () => connector.GetKeys(experience, 0, 10));
            Case("keys empty document", "getkeys", Window(0, 10),
                "<?xml version=\"1.0\"?><ServerResponse />",
                () => connector.GetKeys(experience, 0, 10));
            Case("keys empty reply", "getkeys", Window(0, 10),
                "",
                () => connector.GetKeys(experience, 0, 10));

            var document = new JsonObject { ["pin"] = pin, ["backend"] = "loopback", ["cases"] = cases };
            return Steps.Finish(action, path, "experience-reply-kv", document, cases.Count, "loopback");
        }
        finally
        {
            server.Stop(true);
        }
    }

    static string Doc(params (string Key, string Value)[] fields)
    {
        var builder = new StringBuilder("<?xml version=\"1.0\"?><ServerResponse>");
        foreach ((string key, string value) in fields)
            builder.Append('<').Append(key).Append('>').Append(value).Append("</").Append(key).Append('>');
        return builder.Append("</ServerResponse>").ToString();
    }

    static JsonObject Experience() => new() { ["experience"] = First };

    static JsonObject Key(string key)
    {
        var input = Experience();
        input["key"] = key;
        return input;
    }

    static JsonObject Value(string key, string value)
    {
        var input = Key(key);
        input["value"] = value;
        return input;
    }

    static JsonObject Update(string key, string value, bool check, string original)
    {
        var input = Value(key, value);
        input["check"] = check;
        input["original"] = original;
        return input;
    }

    static JsonObject Window(int start, int count)
    {
        var input = Experience();
        input["start"] = start;
        input["count"] = count;
        return input;
    }

    /// <summary>
    /// The four answers the seven calls give. A null is the connector's own
    /// null from 346, a string is the service's result text or the stored
    /// value, and a `string[]` is `GetKeys`' own array.
    /// </summary>
    static JsonNode Serialize(object value) => value switch
    {
        null => null,
        string[] keys => new JsonArray(keys.Select(key => (JsonNode)key).ToArray()),
        string text => text,
        int number => number,
        _ => throw new InvalidOperationException(
            "unrecorded connector answer " + value.GetType().FullName),
    };
}