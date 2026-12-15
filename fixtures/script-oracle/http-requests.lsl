// == normal ==
key g_req;
string Shape(key k)
{
    string s = (string)k;
    if (llStringLength(s) == 36 && llGetSubString(s, 8, 8) == "-" && llGetSubString(s, 13, 13) == "-" && llGetSubString(s, 18, 18) == "-" && llGetSubString(s, 23, 23) == "-")
    {
        return "yes";
    }
    return "no";
}
default
{
    state_entry()
    {
        // The whole path in one call: the method, media type, custom header and
        // pragma options (LSLSystemAPI.cs 15049-15162), a forged x-secondlife
        // custom header the rule drops (15286-15295), and a body the server sees.
        g_req = llHTTPRequest("http://127.0.0.1:45371/normal",
            [HTTP_METHOD, "POST", HTTP_MIMETYPE, "application/json",
             HTTP_CUSTOM_HEADER, "X-Test-Header", "test-value",
             HTTP_CUSTOM_HEADER, "X-SecondLife-Shard", "forged",
             HTTP_PRAGMA_NO_CACHE, 1],
            "body-payload");
        llSay(0, "req-shape " + Shape(g_req));
    }

    http_response(key id, integer status, list metadata, string body)
    {
        // The event's four arguments (AsyncCommand/Plugins/HttpRequest.cs 58-118):
        // the id matching the key the call returned, the status, the empty
        // metadata list, and the body with its \r removed (HttpRequestModule.cs 672-680).
        llSay(0, "status " + (string)status);
        llSay(0, "meta " + (string)llGetListLength(metadata));
        string match = "no";
        if ((string)id == (string)g_req)
        {
            match = "yes";
        }
        llSay(0, "match " + match);
        llSay(0, "body [" + body + "]");
        llSay(0, "bodylen " + (string)llStringLength(body));
    }
}
// == refusals ==
default
{
    state_entry()
    {
        // The odd list: a flag with no value (LSLSystemAPI.cs 15084-15088).
        key k1 = llHTTPRequest("http://127.0.0.1:45372/refusals", [1], "");
        llSay(0, "r1 " + (string)k1);
        // The float flag: the list writes 1.0 as "1.000000" (GetLSLStringItem),
        // which does not parse as an integer (15090-15096).
        key k2 = llHTTPRequest("http://127.0.0.1:45372/refusals", [1.0, "x"], "");
        llSay(0, "r2 " + (string)k2);
        // HTTP_CUSTOM_HEADER without its value (15099-15104).
        key k3 = llHTTPRequest("http://127.0.0.1:45372/refusals", [5, "X-A"], "");
        llSay(0, "r3 " + (string)k3);
        // Content-Type as a custom header: the runtime error (15114-15118).
        key k4 = llHTTPRequest("http://127.0.0.1:45372/refusals", [5, "Content-Type", "text/plain"], "");
        llSay(0, "r4 " + (string)k4);
        // The outbound filter's refusal (15069-15072, 15193-15203): the shout
        // with its lowercase-r command name, the 1 s sleep, the empty string.
        string s5 = llHTTPRequest("http://10.1.2.3/x", [], "");
        llSay(0, "r5 [" + s5 + "]");
        llSay(0, "tail");
    }
}
// == headers ==
key g_a;
key g_b;
string Shape(key k)
{
    string s = (string)k;
    if (llStringLength(s) == 36 && llGetSubString(s, 8, 8) == "-" && llGetSubString(s, 13, 13) == "-" && llGetSubString(s, 18, 18) == "-" && llGetSubString(s, 23, 23) == "-")
    {
        return "yes";
    }
    return "no";
}
default
{
    state_entry()
    {
        // A kept header, a duplicate merged with ", " under one spelling, and
        // the three drops: the reserved prefix, the bad token, the non-fatal
        // forbidden name (the rule 15286-15295, the loop 15106-15147).
        g_a = llHTTPRequest("http://127.0.0.1:45373/headers",
            [HTTP_CUSTOM_HEADER, "X-Keep", "one",
             HTTP_CUSTOM_HEADER, "X-Dup", "a",
             HTTP_CUSTOM_HEADER, "X-Dup", "b",
             HTTP_CUSTOM_HEADER, "X-SecondLife-Owner-Key", "forged",
             HTTP_CUSTOM_HEADER, "X Bad", "v",
             HTTP_CUSTOM_HEADER, "Accept-Encoding", "gzip"],
            "");
        llSay(0, "a-shape " + Shape(g_a));
        // The proxy- prefix: the shout with the name's parameter index and the
        // empty string, nothing sent (15129-15135).
        string c = llHTTPRequest("http://127.0.0.1:45373/headers",
            [HTTP_METHOD, "GET", HTTP_CUSTOM_HEADER, "proxy-x", "v"], "");
        llSay(0, "c [" + c + "]");
        // A name and value past 253 units together: the shout and the empty
        // string, nothing sent (15137-15141).
        string d = llHTTPRequest("http://127.0.0.1:45373/headers",
            [HTTP_CUSTOM_HEADER, "X-Long", "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx"], "");
        llSay(0, "d [" + d + "]");
        llSay(0, "tail");
    }

    http_response(key id, integer status, list metadata, string body)
    {
        if ((string)id == (string)g_a)
        {
            llSay(0, "resp-a " + (string)status);
            // Nine custom headers: the ninth meets the excess rule, which
            // shouts and continues, so the request goes out with eight
            // (15124-15128). Chained through the handler so the server sees a
            // then b in that order.
            g_b = llHTTPRequest("http://127.0.0.1:45373/headers",
                [HTTP_CUSTOM_HEADER, "X-1", "v", HTTP_CUSTOM_HEADER, "X-2", "v",
                 HTTP_CUSTOM_HEADER, "X-3", "v", HTTP_CUSTOM_HEADER, "X-4", "v",
                 HTTP_CUSTOM_HEADER, "X-5", "v", HTTP_CUSTOM_HEADER, "X-6", "v",
                 HTTP_CUSTOM_HEADER, "X-7", "v", HTTP_CUSTOM_HEADER, "X-8", "v",
                 HTTP_CUSTOM_HEADER, "X-9", "v"],
                "");
            llSay(0, "b-shape " + Shape(g_b));
        }
        else
        {
            llSay(0, "resp-b " + (string)status);
        }
    }
}
// == mimetype ==
key g_ok;
string Shape(key k)
{
    string s = (string)k;
    if (llStringLength(s) == 36 && llGetSubString(s, 8, 8) == "-" && llGetSubString(s, 13, 13) == "-" && llGetSubString(s, 18, 18) == "-" && llGetSubString(s, 23, 23) == "-")
    {
        return "yes";
    }
    return "no";
}
default
{
    state_entry()
    {
        // A bare word is not a media type (HttpRequestMimeType.IsValid,
        // IHttpRequests.cs 47-52): the shout, the empty string and the 1 s
        // sleep, nothing sent (LSLSystemAPI.cs 15148-15159).
        string m = llHTTPRequest("http://127.0.0.1:45374/mime", [HTTP_MIMETYPE, "json"], "x");
        llSay(0, "m [" + m + "]");
        g_ok = llHTTPRequest("http://127.0.0.1:45374/mime", [HTTP_MIMETYPE, "application/json"], "x");
        llSay(0, "ok-shape " + Shape(g_ok));
        llSay(0, "tail");
    }

    http_response(key id, integer status, list metadata, string body)
    {
        if ((string)id == (string)g_ok)
        {
            llSay(0, "resp-a " + (string)status);
            // The no-body request: a valid media type with an empty body sends
            // no Content-Type line at all — the content headers ride datalen > 0
            // (HttpRequestModule.cs 618-637). Chained so the server sees it second.
            llHTTPRequest("http://127.0.0.1:45374/mime", [HTTP_MIMETYPE, "text/plain"], "");
        }
        else
        {
            llSay(0, "resp-b " + (string)status);
        }
    }
}
// == bodylen ==
integer g_step;

// The function before the state block, the exact-text helpers' order: the
// chain through the response handler fires the next request, so the three
// completions land in the script's own order.
Fire()
{
    string url = "http://127.0.0.1:45375/body3000";
    if (g_step == 1)
    {
        llHTTPRequest(url, [], "");
    }
    else if (g_step == 2)
    {
        llHTTPRequest(url, [HTTP_BODY_MAXLENGTH, "5000"], "");
    }
    else if (g_step == 3)
    {
        llHTTPRequest(url, [HTTP_BODY_MAXLENGTH, "10"], "");
    }
}

default
{
    state_entry()
    {
        g_step = 1;
        Fire();
        llSay(0, "armed");
    }

    http_response(key id, integer status, list metadata, string body)
    {
        // The read cap the module applied: the default 2048, the explicit 5000
        // and the 10 clamped up to 64 (HttpRequestModule.cs 386-395, 668-670).
        llSay(0, "b" + (string)g_step + " " + (string)status + " " + (string)llStringLength(body));
        g_step = g_step + 1;
        Fire();
    }
}
// == failure ==
key g_f;
string Shape(key k)
{
    string s = (string)k;
    if (llStringLength(s) == 36 && llGetSubString(s, 8, 8) == "-" && llGetSubString(s, 13, 13) == "-" && llGetSubString(s, 18, 18) == "-" && llGetSubString(s, 23, 23) == "-")
    {
        return "yes";
    }
    return "no";
}
default
{
    state_entry()
    {
        // A port nothing listens on: the connect fails, the module shapes the
        // completion as 499 with the exception's message as the body
        // (HttpRequestModule.cs 684-692, 764-771) and the response event
        // still arrives. The message text is .NET's own and not recorded;
        // the status is.
        g_f = llHTTPRequest("http://127.0.0.1:45399/x", [], "");
        llSay(0, "f " + Shape(g_f));
    }

    http_response(key id, integer status, list metadata, string body)
    {
        string match = "no";
        if ((string)id == (string)g_f)
        {
            match = "yes";
        }
        llSay(0, "fstatus " + (string)status + " match " + match);
    }
}
// == redirect ==
integer g_step;

// The function before the state block, the exact-text helpers' order.
Fire()
{
    string url = "http://127.0.0.1:45376";
    if (g_step == 1)
    {
        llHTTPRequest(url + "/r302", [], "");
    }
    else if (g_step == 2)
    {
        llHTTPRequest(url + "/rloop", [], "");
    }
    else if (g_step == 3)
    {
        llHTTPRequest(url + "/rnoloc", [], "");
    }
    else if (g_step == 4)
    {
        llHTTPRequest(url + "/rblocked", [], "");
    }
}

default
{
    state_entry()
    {
        g_step = 1;
        Fire();
        llSay(0, "armed");
    }

    http_response(key id, integer status, list metadata, string body)
    {
        // The four redirect outcomes (HttpRequestModule.cs 697-762): the 302
        // followed to a 200, the self-loop refused at the tenth hop, the 302
        // with no location and the 302 to a blacklisted address, the last
        // three with the module's own text as the body. Chained so the hops
        // and the completions stay in order.
        llSay(0, "r" + (string)g_step + " " + (string)status + " [" + body + "]");
        g_step = g_step + 1;
        Fire();
    }
}
// == cap ==
string Zero(key k)
{
    if ((string)k == "00000000-0000-0000-0000-000000000000")
    {
        return "zero";
    }
    return "key";
}

default
{
    state_entry()
    {
        // Eleven calls in one drive at a server that holds every response: ten
        // stay in flight (tracked at the start, AsyncCommand/Plugins/HttpRequest.cs
        // 182-194) and the eleventh meets the per-object cap of ten (172): the
        // all-zeros key with no shout, and the 80 ms sleep behind it
        // (LSLSystemAPI.cs 15171-15180, HTTP_CAPPED_DELAY 282). No
        // http_response handler: the held responses post to a queue nobody
        // reads, and the strict counts below are the twelve marks and nothing else.
        //
        // The verdicts are collected and said after the loop rather than as each
        // call returns. The section reads the cap's sleep under a frozen engine
        // clock, and every llSay takes the chat's own pause - ChatSleep's 15 ms
        // (258-260), called after the send (1675) - which a frozen clock never
        // lets expire. A say inside the loop would park the script at the first
        // one, before the eleventh call ever ran.
        list verdicts = [];
        integer i = 0;
        for (; i < 11; i++)
        {
            key k = llHTTPRequest("http://127.0.0.1:45377/cap", [], "");
            verdicts = verdicts + [Zero(k)];
        }
        for (i = 0; i < 11; i++)
        {
            llSay(0, "c" + (string)i + " " + llList2String(verdicts, i));
        }
        llSay(0, "tail");
    }
}
// == nomodule ==
default
{
    state_entry()
    {
        // No IHttpRequestModule on the scene: the call answers the all-zeros
        // key before the throttle or the filter (LSLSystemAPI.cs 15052-15054),
        // with no sleep and no shout. Port 9 is never contacted.
        key k = llHTTPRequest("http://127.0.0.1:9/x", [], "");
        llSay(0, "k " + (string)k);
        llSay(0, "tail");
    }
}
