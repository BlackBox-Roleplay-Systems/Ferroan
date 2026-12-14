default
{
    state_entry()
    {
        llSay(0, "free0 " + (string)llGetFreeURLs());
        key k1 = llRequestURL();
        llSay(0, "req " + (string)k1);
        key k2 = llRequestSecureURL();
        llSay(0, "sec " + (string)k2);
        llSay(0, "free1 " + (string)llGetFreeURLs());
        llReleaseURL("http://localhost:9/lslhttp/00000000-0000-0000-0000-000000000000/");
        llSay(0, "free2 " + (string)llGetFreeURLs());
    }
    http_request(key id, string status, string body)
    {
        llSay(0, "event " + status + " " + (string)id + " [" + body + "]");
        if (status == "URL_REQUEST_GRANTED")
        {
            llReleaseURL(body);
            llSay(0, "released " + body + " free " + (string)llGetFreeURLs());
            llReleaseURL(body);
            llSay(0, "released-again " + body + " free " + (string)llGetFreeURLs());
        }
    }
}
