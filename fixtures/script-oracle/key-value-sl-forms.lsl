list q;
ask(key k, string tag) { q += [k, tag]; if (k) return; llSay(0, "not-a-key|" + tag); }
default
{
    state_entry()
    {

        llSay(0, "slc " + llCreateKeyValueSL("a", "1"));
        llSay(0, "slr " + llReadKeyValueSL("a"));
        llSay(0, "slu " + llUpdateKeyValueSL("a", "2", "1"));
        llSay(0, "slbad " + llUpdateKeyValueSL("a", "3", "1"));
        llSay(0, "sldup " + llCreateKeyValueSL("a", "9"));
        llSay(0, "slmiss " + llReadKeyValueSL("zz"));
        llSay(0, "slempty " + llCreateKeyValueSL("e", ""));
        llSay(0, "slepty-read " + llReadKeyValueSL("e"));
        llSay(0, "slnew " + llUpdateKeyValueSL("n", "v", ""));
        ask(llReadKeyValue("n"), "n-read");
        llSay(0, "asked");
    }
    dataserver(key id, string data)
    {
        integer i = llListFindList(q, [id]);
        if (i < 0) llSay(0, "unknown|" + data);
        else llSay(0, llList2String(q, i + 1) + " " + (string)llStringLength(data) + " " + llGetSubString(data, 0, 3) + " " + llGetSubString(data, -1, -1));
    }
}
