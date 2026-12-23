list q;
ask(key k, string tag) { q += [k, tag]; if (k) return; llSay(0, "not-a-key|" + tag); }
default
{
    state_entry()
    {

        ask(llCreateKeyValue("a", "1"), "create");
        ask(llReadKeyValue("a"), "read");
        ask(llUpdateKeyValue("a", "2", TRUE, "1"), "update");
        ask(llUpdateKeyValue("a", "2", "1"), "update3");
        llSay(0, "slc " + llCreateKeyValueSL("a", "1"));
        llSay(0, "slr " + llReadKeyValueSL("a"));
        llSay(0, "slu " + llUpdateKeyValueSL("a", "2", "1"));
        llSay(0, "asked");
    }
    dataserver(key id, string data)
    {
        integer i = llListFindList(q, [id]);
        if (i < 0) llSay(0, "unknown|" + data);
        else llSay(0, llList2String(q, i + 1) + " " + (string)llStringLength(data) + " " + llGetSubString(data, 0, 3) + " " + llGetSubString(data, -1, -1));
    }
}
