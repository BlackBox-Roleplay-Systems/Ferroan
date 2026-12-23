list q;
ask(key k, string tag) { q += [k, tag]; if (k) return; llSay(0, "not-a-key|" + tag); }
default
{
    state_entry()
    {

        ask(llCreateKeyValue("a", "12345"), "create");
        ask(llCreateKeyValue("b", "12345"), "full");
        ask(llUpdateKeyValue("a", "123456789", FALSE, ""), "update-full");
        llSay(0, "asked");
    }
    dataserver(key id, string data)
    {
        integer i = llListFindList(q, [id]);
        if (i < 0) llSay(0, "unknown|" + data);
        else llSay(0, llList2String(q, i + 1) + " " + (string)llStringLength(data) + " " + llGetSubString(data, 0, 3) + " " + llGetSubString(data, -1, -1));
    }
}
