default
{
    state_entry()
    {
        key k = llRequestURL();
        llSay(0, "granted " + (string)k);
    }
    http_request(key id, string method, string body)
    {
        if (method == "URL_REQUEST_GRANTED")
            return;
        llSay(0, "hit " + (string)id + " [" + body + "]");
        llSay(0, "ua [" + llGetHTTPHeader(id, "user-agent") + "]");
        llSay(0, "ct [" + llGetHTTPHeader(id, "content-type") + "]");
        llSay(0, "ct-sent [" + llGetHTTPHeader(id, "Content-Type") + "]");
        llSay(0, "miss [" + llGetHTTPHeader(id, "x-not-sent") + "]");
        llSay(0, "remote [" + llGetHTTPHeader(id, "x-remote-ip") + "]");
        llSay(0, "query [" + llGetHTTPHeader(id, "x-query-string") + "]");
        llSay(0, "path [" + llGetHTTPHeader(id, "x-path-info") + "]");
        llSay(0, "url [" + llGetHTTPHeader(id, "x-script-url") + "]");
        if (body == "bad")
        {
            llSay(0, "bad-ua [" + llGetHTTPHeader(NULL_KEY, "user-agent") + "]");
            llSetContentType(NULL_KEY, 5);
            llHTTPResponse(NULL_KEY, 200, "bad");
        }
        else if (body == "html")
            llSetContentType(id, 1);
        else if (body == "ossl")
            osSetContentType(id, "application/x-ferroan-probe");
        else if (body != "none" && body != "first")
            llSetContentType(id, (integer)body);
        llSay(0, "answered " + body);
        if (body == "first")
            llHTTPResponse(id, 501, "body " + body);
        else
            llHTTPResponse(id, 200, "body " + body);
        llHTTPResponse(id, 500, "second");
        llHTTPResponse(id, 503, "third");
    }
}
