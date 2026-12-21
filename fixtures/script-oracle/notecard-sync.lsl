// == line ==
default
{
    state_entry()
    {
        llSay(0, "line0=" + llGetNotecardLineSync("card", 0));
        llSay(0, "line1=" + llGetNotecardLineSync("card", 1));
        llSay(0, "line2=" + llGetNotecardLineSync("card", 2));
        llSay(0, "line3=" + llGetNotecardLineSync("card", 3));
        llSay(0, "line-neg=" + llGetNotecardLineSync("card", -1));
        string bigline = llGetNotecardLineSync("long", 1);
        llSay(0, "long-1399=" + llGetSubString(bigline, 1399, 1399));
        llSay(0, "long-1400=" + llGetSubString(bigline, 1400, 1400));
        llSay(0, "long-head=" + llGetSubString(bigline, 0, 3));
        llSay(0, "long-tail=" + llGetSubString(bigline, 1396, 1399));
        llSay(0, "long-past=" + llGetNotecardLineSync("many", 70));
        llSay(0, "done");
    }
}
// == line-miss ==
default
{
    state_entry()
    {
        llSay(0, "miss=" + llGetNotecardLineSync("nope", 0));
        llSay(0, "empty=" + llGetNotecardLineSync("", 0));
        llSay(0, "uuid=" + llGetNotecardLineSync("00000000-0000-0000-0000-000003760004", 0));
        llSay(0, "uuid-again=" + llGetNotecardLineSync("00000000-0000-0000-0000-000003760004", 3));
        llSay(0, "done");
    }
}
// == find-int ==
default
{
    state_entry()
    {
        llSay(0, "from0=" + (string)llFindNotecardTextSync("card", "l", 0, 1));
        llSay(0, "from2=" + (string)llFindNotecardTextSync("card", "a", 2, 0));
        llSay(0, "from-late=" + (string)llFindNotecardTextSync("card", "a", 1, 1));
        llSay(0, "fold=" + (string)llFindNotecardTextSync("card", "ALPHA", 0, 0));
        llSay(0, "no-fold=" + (string)llFindNotecardTextSync("card", "ALPHA", 0, 1));
        llSay(0, "negative-from=" + (string)llFindNotecardTextSync("card", "a", -5, 0));
        llSay(0, "miss=" + (string)llFindNotecardTextSync("nope", "a", 0, 0));
        llSay(0, "empty-name=" + (string)llFindNotecardTextSync("", "a", 0, 0));
        llSay(0, "done");
    }
}
// == find-list ==
string items(list v)
{
    integer n = llGetListLength(v);
    string s = "";
    integer i;
    for (i = 0; i < n; i++)
    {
        if (i > 0) s = s + ", ";
        s = s + llList2String(v, i);
    }
    return s;
}

default
{
    state_entry()
    {
        llSay(0, "list=" + items(llFindNotecardTextSync("card", "[ab]", 0, 0, [])));
        llSay(0, "list-len=" + (string)llGetListLength(llFindNotecardTextSync("card", "[ab]", 0, 0, [])));
        llSay(0, "cap=" + (string)llGetListLength(llFindNotecardTextSync("many", "[0-9]+", 0, 0, [])));
        llSay(0, "cap-five=" + (string)llGetListLength(llFindNotecardTextSync("many", "[0-9]+", 0, 5, [])));
        llSay(0, "skip=" + items(llFindNotecardTextSync("many", "[0-9]+", 68, 0, [])));
        llSay(0, "skip-past=" + (string)llGetListLength(llFindNotecardTextSync("many", "[0-9]+", 99, 0, [])));
        llSay(0, "nomatch=" + (string)llGetListLength(llFindNotecardTextSync("card", "z", 0, 0, [])));
        llSay(0, "bad=" + (string)llGetListLength(llFindNotecardTextSync("card", "(a", 0, 0, [])));
        llSay(0, "nak=" + items(llFindNotecardTextSync("nope", "[ab]", 0, 0, [])));
        llSay(0, "nak-bad=" + items(llFindNotecardTextSync("nope", "(a", 0, 0, [])));
        llSay(0, "done");
    }
}
// == count ==
key gQ;
default
{
    state_entry()
    {
        gQ = llFindNotecardTextCount("card", "[ab]", []);
        if (gQ == NULL_KEY) llSay(0, "key null");
        else llSay(0, "key set");
        llSay(0, "bad-key=" + (string)(llFindNotecardTextCount("card", "(a", []) == NULL_KEY));
        llSay(0, "miss-key=" + (string)(llFindNotecardTextCount("nope", "[ab]", []) == NULL_KEY));
        llSay(0, "miss-and-bad-key=" + (string)(llFindNotecardTextCount("nope", "(a", []) == NULL_KEY));
        llSay(0, "done");
    }
    dataserver(key q, string data)
    {
        if (q == gQ) llSay(0, "count=" + data);
        else llSay(0, "stray");
    }
}
// == os ==
default
{
    state_entry()
    {
        llSay(0, "os-line0=" + osGetNotecardLine("card", 0));
        llSay(0, "os-line2=" + osGetNotecardLine("card", 2));
        llSay(0, "os-line3=" + osGetNotecardLine("card", 3));
        llSay(0, "os-neg=" + osGetNotecardLine("card", -1));
        string all = osGetNotecard("card");
        llSay(0, "os-all=" + all);
        llSay(0, "os-count=" + (string)osGetNumberOfNotecardLines("card"));
        llSay(0, "os-many-count=" + (string)osGetNumberOfNotecardLines("many"));
        llSay(0, "os-miss-line=" + osGetNotecardLine("nope", 0));
        llSay(0, "os-miss-all=" + osGetNotecard("nope"));
        llSay(0, "os-miss-count=" + (string)osGetNumberOfNotecardLines("nope"));
        llSay(0, "os-uuid-miss=" + osGetNotecardLine("00000000-0000-0000-0000-000003760004", 0));
        llSay(0, "done");
    }
}
// == os-denied ==
default
{
    state_entry()
    {
        llSay(0, "before");
        string s = osGetNotecard("card");
        llSay(0, "after " + s);
    }
}
// == find-crlf ==
string items(list v)
{
    integer n = llGetListLength(v);
    string s = "";
    integer i;
    for (i = 0; i < n; i++)
    {
        if (i > 0) s = s + ", ";
        s = s + llList2String(v, i);
    }
    return s;
}

key gQ;
default
{
    state_entry()
    {
        llSay(0, "dollar=" + items(llFindNotecardTextSync("crlf", "a$", 0, 0, [])));
        llSay(0, "dollar-len=" + (string)llGetListLength(llFindNotecardTextSync("crlf", "a$", 0, 0, [])));
        llSay(0, "cr=" + items(llFindNotecardTextSync("crlf", "\\r$", 0, 0, [])));
        llSay(0, "cr-len=" + (string)llGetListLength(llFindNotecardTextSync("crlf", "\\r$", 0, 0, [])));
        llSay(0, "any=" + items(llFindNotecardTextSync("crlf", ".+", 0, 0, [])));
        llSay(0, "any-len=" + (string)llGetListLength(llFindNotecardTextSync("crlf", ".+", 0, 0, [])));
        llSay(0, "int-a=" + (string)llFindNotecardTextSync("crlf", "a", 0, 1));
        llSay(0, "int-from1=" + (string)llFindNotecardTextSync("crlf", "a", 1, 1));
        gQ = llFindNotecardTextCount("crlf", "a$", []);
        if (gQ == NULL_KEY) llSay(0, "key null");
        else llSay(0, "key set");
        llSay(0, "done");
    }
    dataserver(key q, string data)
    {
        if (q == gQ) llSay(0, "count=" + data);
        else llSay(0, "stray");
    }
}
