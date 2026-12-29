// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// Inputs for ServerUtils. The outputs are whatever that C# returns.

using System.Text;
using OpenMetaverse;

namespace Ferroan.HttpOracle;

static class Cases
{
    internal static List<Case> Build()
    {
        List<Case> cases = [];

        void QueryParse(string id, string raw) =>
            cases.Add(new Case(id, "query-parse", raw, null));

        void QueryBuild(string id, Dictionary<string, object> value) =>
            cases.Add(new Case(id, "query-build", null, value));

        void XmlBuild(string id, Dictionary<string, object> value) =>
            cases.Add(new Case(id, "xml-build", null, value));

        void XmlParse(string id, string raw) =>
            cases.Add(new Case(id, "xml-parse", raw, null));

        void XmlStreamParse(string id, string raw) =>
            cases.Add(new Case(id, "xml-stream-parse", raw, null));


        QueryParse("query-empty", "");
        QueryParse("query-one", "a=1");
        QueryParse("query-two", "a=1&b=2");
        QueryParse("query-space-plus", "a=hello+world");
        QueryParse("query-space-pct", "a=hello%20world");
        QueryParse("query-list", "q[]=a&q[]=b");
        QueryParse("query-list-empty", "q[]=&q[]=b");
        QueryParse("query-dup", "a=1&a=2");
        QueryParse("query-list-then-scalar", "a[]=1&a=2");
        QueryParse("query-scalar-then-list", "a=1&a[]=2");
        QueryParse("query-blank-name", "&=x&a=1");
        QueryParse("query-empty-value", "a=&b");
        QueryParse("query-raw-whitespace", "a=   ");
        QueryParse("query-plus-only", "a=+");
        QueryParse("query-pct-space", "a=%20");
        QueryParse("query-equals-in-value", "a=b=c");
        QueryParse("query-encoded-list-name", "a%5B%5D=x");
        QueryParse("query-empty-list-name", "[]=x");
        QueryParse("query-unicode", "n=%C3%A9");
        QueryParse("query-u-escape", "n=%u00e9");
        QueryParse("query-bad-pct", "a=%zz&b=%2&c=%2G");
        QueryParse("query-encoded-amp", "a=x%26y");
        QueryParse("query-key-space", "a%20b=c");
        QueryParse("query-trailing-amp", "a=1&");

        QueryBuild("query-build-empty-value", Map(("a", "")));
        QueryBuild("query-build-two", Map(("a", "1"), ("b", "2")));
        QueryBuild("query-build-space", Map(("a", "hello world")));
        QueryBuild("query-build-list", Map(("q", new List<string> { "a", "b" })));
        QueryBuild("query-build-list-empty", Map(("q", new List<string> { "", "b" })));
        QueryBuild("query-build-bool-int", Map(("ok", true), ("n", 1)));
        QueryBuild("query-build-sweep", Map(("s", AsciiSweep())));
        QueryBuild("query-build-json", Map(("blob", Map(("id", "one"), ("name", "Ada")))));
        QueryBuild("query-build-json-again", Map(("blob", Map(("id", "two")))));
        QueryBuild("query-build-json-uuid", Map(("blob", Map(
            ("id", new UUID("00112233-4455-6677-8899-aabbccddeeff")),
            ("tags", new List<string> { "a", "b" })))));
        QueryBuild("query-build-null", Map(("a", "1"), ("gone", null)));

        XmlBuild("xml-empty", Map());
        XmlBuild("xml-flat", Map(("Success", "true"), ("Message", "hello")));
        XmlBuild("xml-nested", Map(("friend0", Map(("Principal", "abc"), ("Flags", "1")))));
        XmlBuild("xml-null-skip", Map(("keep", "yes"), ("skip", null), ("after", "1")));
        XmlBuild("xml-escape", Map(("text", "a<b>&\"'")));
        XmlBuild("xml-names", Map(
            ("a b", "1"),
            ("a:b", "2"),
            ("1abc", "3"),
            ("xml", "4"),
            ("_x0020_", "5"),
            ("ok", "6"),
            ("café", "7")));
        XmlBuild("xml-empty-string", Map(("a", "")));
        XmlBuild("xml-unicode", Map(("city", "Malmö")));
        XmlBuild("xml-bool-int", Map(("ok", true), ("n", 1)));
        XmlBuild("xml-two-lists", Map(
            ("one", Map(("a", "1"))),
            ("two", Map(("b", "2")))));
        XmlBuild("xml-empty-key", Map(("", "x")));

        XmlParse("xml-garbage", "not xml");
        XmlParse("xml-no-root", "<other>a</other>");
        XmlParse("xml-comment", "<!-- note --><ServerResponse><a>1</a></ServerResponse>");
        XmlParse("xml-pretty", """
            <?xml version="1.0"?>
            <ServerResponse>
              <a>1</a>
              <b>2</b>
            </ServerResponse>
            """);
        XmlParse("xml-bad-child", "<ServerResponse><a>1<b>2</b></a></ServerResponse>");
        XmlParse("xml-other-type", "<ServerResponse><a type=\"Foo\">bar</a></ServerResponse>");
        XmlParse("xml-empty-list", "<ServerResponse><Friends type=\"List\" /></ServerResponse>");
        XmlParse("xml-char-ref", "<ServerResponse><a>&#65;&#x42;</a></ServerResponse>");
        XmlParse("xml-empty-input", "");
        XmlParse("xml-sibling-after-list", "<ServerResponse><group type=\"List\"><a>1</a></group><after>2</after></ServerResponse>");
        XmlParse("xml-cdata", "<ServerResponse><a><![CDATA[x<y]]></a></ServerResponse>");
        XmlParse("xml-space-text", "<ServerResponse><a> a </a></ServerResponse>");

        // Q583. A character written in the form body is already complete, so a
        // surrogate pair is only assembled from `%uXXXX`; the pin returns both.
        QueryParse("query-astral-raw", "n=\U0001F98A");
        QueryParse("query-astral-percent", "n=%F0%9F%A6%8A");
        QueryParse("query-surrogate-pair", "n=%uD83E%uDD8A");
        QueryParse("query-lone-high-surrogate", "n=%uD800");
        QueryParse("query-lone-low-surrogate", "n=%uDC00");
        QueryParse("query-bmp-raw", "n=\u00E9\u00FC");
        // Q583. The XML 1.0 `Char` production rejects a control character in
        // text, in CDATA and in a numeric reference, and the pin answers an
        // empty map for each. An attribute value follows the same production;
        // these two cases measure it.
        XmlParse("xml-control-text", "<ServerResponse><a>\u0001x</a></ServerResponse>");
        XmlParse("xml-cdata-control", "<ServerResponse><a><![CDATA[\u0001]]></a></ServerResponse>");
        XmlParse("xml-entity-control", "<ServerResponse><a>&#1;</a></ServerResponse>");
        XmlParse("xml-comment-in-text", "<ServerResponse><a>x<!-- c -->y</a></ServerResponse>");
        XmlParse("xml-cdata-then-sibling", "<ServerResponse><a><![CDATA[x<y]]></a><b>2</b></ServerResponse>");
        XmlParse("xml-attribute-control", "<ServerResponse><a type=\"\u0001\">x</a></ServerResponse>");
        XmlParse("xml-attribute-list-control", "<ServerResponse><a type=\"List\" note=\"\u0001\"><b>1</b></a></ServerResponse>");

        // Q854. `ServerUtils` has two `ParseXmlResponse` overloads and they do
        // not answer the same for the same bytes. The `string` one (509-526)
        // wraps the reader in `try`/`catch` and returns an empty map at 525, so
        // an undecodable document is logged and dropped. The `Stream` one
        // (537-545) has no `catch` and so lets whatever `ScanXmlResponse`
        // raised at 477 reach its caller. Each case below records both readings
        // of one input, which is what makes the difference measured rather than
        // asserted: the move's decode keeps the `Stream` one's, every other
        // connector reply keeps the `string` one's.
        //
        // The first is the body Q854's independent review posted at a healthy
        // `MOVEITEMS`: a `ServerResponse` whose `RESULT` is opened and never
        // closed.
        XmlStreamParse("xml-stream-truncated-result", "<ServerResponse><RESULT>");
        XmlStreamParse("xml-stream-mismatched-end", "<ServerResponse><RESULT>1</wrong>");
        XmlStreamParse("xml-stream-garbage", "not xml");
        XmlStreamParse("xml-stream-bad-child", "<ServerResponse><a>1<b>2</b></a></ServerResponse>");
        XmlStreamParse("xml-stream-no-server-response", "<other>a</other>");
        XmlStreamParse("xml-stream-empty", "");
        // The controls: bytes both overloads read, recorded so that a reader can
        // tell a case above apart from a case where neither throws.
        XmlStreamParse("xml-stream-result-true", "<ServerResponse><RESULT>True</RESULT></ServerResponse>");
        XmlStreamParse("xml-stream-result-false", "<ServerResponse><RESULT>False</RESULT></ServerResponse>");
        XmlStreamParse("xml-stream-list", "<ServerResponse><item type=\"List\"><ID>1</ID></item></ServerResponse>");

        // Q854. `ReadToFollowing` at 541 is a forward scan over nodes and not a
        // parse of the whole document, so what it throws on is narrower than
        // "the document is not well formed": it reads past character data and
        // past elements that are not the root. These four measure where the
        // scan stops throwing, which is what decides whether Ferroan's scan
        // skips text or refuses it.
        XmlStreamParse("xml-stream-leading-text", "hello <ServerResponse><RESULT>True</RESULT></ServerResponse>");
        XmlStreamParse("xml-stream-root-after-element", "<other>a</other><ServerResponse><RESULT>True</RESULT></ServerResponse>");
        XmlStreamParse("xml-stream-broken-tag", "<ServerResponsed");
        XmlStreamParse("xml-stream-mismatched-root", "<a></b>");
        // The scan's two ends: an element it never sees closed, and a document
        // type declaration, which the reader's settings prohibit. Neither is
        // character data a forward scan reads past, and which of the two the
        // pin refuses is measured here rather than assumed.
        XmlStreamParse("xml-stream-unterminated-element", "<other>a");
        XmlStreamParse("xml-stream-doctype", "<!DOCTYPE x><ServerResponse><RESULT>1</RESULT></ServerResponse>");
        // And the same question inside the root, where the scan has stopped and
        // `ScanXmlResponse` reads children: character data before the first
        // child and between two. The reader's `IgnoreWhitespace` (530) trims
        // what is only whitespace; whether it reads past what is not is measured
        // here, because a strict caller has to know which.
        XmlStreamParse("xml-stream-text-before-child", "<ServerResponse>text<a>1</a></ServerResponse>");
        XmlStreamParse("xml-stream-text-between-children", "<ServerResponse><a>1</a>text</ServerResponse>");

        // Q854's independent review, its first finding: character data that is
        // not character data. The first body is the reviewer's — a service that
        // answers a plain-text error instead of a document. `&` opens an entity
        // or a character reference and nothing else is character data, so the
        // scan at 541 throws where it reads past the text of
        // `xml-stream-garbage` above, and the two overloads part again here: the
        // `string` one catches at 520 and answers `[]`, the `Stream` one has
        // nothing to catch with. The next two put the same byte where each of
        // the scan's three reads past text meets it — before the root and
        // between two children — so the fix cannot be made at one of them.
        XmlStreamParse("xml-stream-bare-ampersand", "Missing IDLIST & DESTLIST");
        XmlStreamParse(
            "xml-stream-ampersand-before-root",
            "a & b <ServerResponse><RESULT>True</RESULT></ServerResponse>");
        XmlStreamParse(
            "xml-stream-ampersand-between-children",
            "<ServerResponse><a>1</a>&<b>2</b></ServerResponse>");
        // The control beside them, and the half of the finding that says what
        // must keep working: a reference the reader resolves *is* character data
        // it reads past, which is what makes `xml-stream-leading-text` answer.
        // A fix that refused every `&` in skipped text would redden this.
        XmlStreamParse(
            "xml-stream-entity-in-skipped-text",
            "ok &amp; <ServerResponse><RESULT>True</RESULT></ServerResponse>");
        XmlStreamParse(
            "xml-stream-character-reference-in-skipped-text",
            "ok &#65; <ServerResponse><RESULT>True</RESULT></ServerResponse>");
        // And the other string XML forbids inside character data, measured here
        // rather than assumed: `]]>` outside a CDATA section, in the element the
        // scan skips over to reach the root.
        XmlStreamParse(
            "xml-stream-close-bracket",
            "<other>a]]>b</other><ServerResponse><RESULT>True</RESULT></ServerResponse>");

        // Q854's independent review of `3a747819a8`, its one FIX: a character
        // reference whose syntax the reader does not have. The first body is the
        // reviewer's — a complete HTTP 200 answer carrying a paragraph in front
        // of two healthy item rows, and an upper-case `&#X` in the paragraph. The
        // reader takes the `&#`, looks for a decimal digit and finds the `X`, so
        // it raises inside `ReadToFollowing` (541) exactly as a bare `&` does,
        // and the two rows behind it are never reached. Lower-case `&#x2014;` is
        // the control the finding names as still valid, and it is character data
        // the reader resolves, so the scan reads past it to the root.
        XmlStreamParse(
            "xml-stream-uppercase-hex-ref-before-root",
            "<p>Inventory unavailable &#X2014; retry later</p>"
                + "<ServerResponse>"
                + "<item><ID>00000000-0000-0000-0000-0000000000d1</ID><Name>one</Name></item>"
                + "<item><ID>00000000-0000-0000-0000-0000000000d2</ID><Name>two</Name></item>"
                + "</ServerResponse>");
        XmlStreamParse(
            "xml-stream-lowercase-hex-ref-in-skipped-text",
            "ok &#x2014; <ServerResponse><RESULT>True</RESULT></ServerResponse>");
        // The same reference inside the element the pin reads rather than past
        // which it scans, so the rule is witnessed where `ScanXmlResponse`'s
        // `ReadElementContentAsString` (477) meets it and not only in `skip_text`.
        XmlStreamParse(
            "xml-stream-uppercase-hex-ref-in-element-text",
            "<ServerResponse><RESULT>a &#X41; b</RESULT></ServerResponse>");
        // And the two other spellings of the same grammar rule, each on the
        // branch of the reader that takes it: a sign is not a digit, in either
        // radix, and the reader raises on both.
        XmlStreamParse("xml-stream-signed-hex-ref", "<ServerResponse><RESULT>&#x+41;</RESULT></ServerResponse>");
        XmlStreamParse("xml-stream-signed-decimal-ref", "<ServerResponse><RESULT>&#+41;</RESULT></ServerResponse>");
        // The control that says where the tightening stops: leading zeros are
        // digits, so this is a reference the reader resolves to `A` and not a
        // refusal. A reader that refused every reference but the shortest would
        // redden this one.
        XmlStreamParse("xml-stream-hex-ref-leading-zeros", "<ServerResponse><RESULT>&#x0041;</RESULT></ServerResponse>");

        // The connector-level answer to the same bytes — what the pin's own
        // `XInventoryServicesConnector` returns or throws for each — is
        // recorded separately, under `fixtures/inventory-move-reply`, by
        // MoveReplyCases.cs. It is a different suite because it calls a
        // different pinned file over a loopback responder, as
        // `fixtures/map-upload` does for the map connector.

        return cases;
    }

    internal static Dictionary<string, object> Map(params (string Key, object Value)[] pairs)
    {
        Dictionary<string, object> map = new(pairs.Length);
        foreach ((string key, object value) in pairs)
            map[key] = value;
        return map;
    }

    static string AsciiSweep()
    {
        StringBuilder builder = new(128);
        for (int i = 0; i < 128; i++)
            builder.Append((char)i);
        return builder.ToString();
    }
}

sealed class Case(string id, string kind, string raw, Dictionary<string, object> value)
{
    internal string Id { get; } = id;
    internal string Kind { get; } = kind;
    internal string Raw { get; } = raw;
    internal Dictionary<string, object> Value { get; } = value;
}
