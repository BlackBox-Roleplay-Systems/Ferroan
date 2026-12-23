list q;
ask(key k, string tag) { q += [k, tag]; if (k) return; llSay(0, "not-a-key|" + tag); }
default
{
    state_entry()
    {

        ask(llCreateKeyValue("a", "one"), "create");
        ask(llReadKeyValue("a"), "read");
        ask(llUpdateKeyValue("a", "two", FALSE, ""), "update");
        ask(llUpdateKeyValue("a", "three", TRUE, "two"), "checked");
        ask(llUpdateKeyValue("a", "four", "three"), "update3");
        ask(llCreateKeyValue("a", "again"), "existing");
        ask(llReadKeyValue("zz"), "missing");
        ask(llCreateKeyValue("e", ""), "empty-create");
        ask(llReadKeyValue("e"), "empty-read");
        ask(llCreateKeyValue("c", "x,y,z"), "commas");
        ask(llReadKeyValue("c"), "commas-read");
        llSay(0, "asked");
    }
    dataserver(key id, string data)
    {
        integer i = llListFindList(q, [id]);
        if (i < 0) llSay(0, "unknown|" + data);
        else llSay(0, llList2String(q, i + 1) + " " + (string)llStringLength(data) + " " + llGetSubString(data, 0, 3) + " " + llGetSubString(data, -1, -1));
    }
}
