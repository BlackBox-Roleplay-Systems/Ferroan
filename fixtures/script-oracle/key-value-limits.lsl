list q;
ask(key k, string tag) { q += [k, tag]; if (k) return; llSay(0, "not-a-key|" + tag); }
default
{
    state_entry()
    {

        string k1011 = ""; integer i; for (i = 0; i < 1011; i++) k1011 += "k";
        string k1012 = k1011 + "k";
        string wide = ""; for (i = 0; i < 506; i++) wide += "é";
        string ewide = ""; for (i = 0; i < 1011; i++) ewide += "é";
        ask(llCreateKeyValue("", "v"), "c0");
        ask(llReadKeyValue(""), "r0");
        ask(llUpdateKeyValue("", "v", FALSE, ""), "u0");
        ask(llCreateKeyValue(k1012, "v"), "c1012");
        ask(llReadKeyValue(k1012), "r1012");
        ask(llUpdateKeyValue(k1012, "v", FALSE, ""), "u1012");
        ask(llCreateKeyValue(wide, "v"), "cwide");
        ask(llReadKeyValue(wide), "rwide");
        ask(llCreateKeyValue(k1011, "v"), "c1011");
        ask(llCreateKeyValue(ewide, "v"), "c-ewide");
        ask(llReadKeyValue(ewide), "r-ewide");
        llSay(0, "slc0 " + llCreateKeyValueSL("", "v"));
        llSay(0, "slr0 " + llReadKeyValueSL(""));
        llSay(0, "slu0 " + llUpdateKeyValueSL("", "v", ""));
        llSay(0, "slcwide " + llCreateKeyValueSL(wide, "v"));
        llSay(0, "slcewide " + llCreateKeyValueSL(ewide, "v"));
        llSay(0, "slrewide " + llReadKeyValueSL(ewide));
        string x = "x"; for (i = 0; i < 12; i++) x += x;
        string x4095 = llGetSubString(x, 0, 4094);
        ask(llCreateKeyValue("v4095", x4095), "v4095");
        ask(llCreateKeyValue("v4096", x), "v4096");
        ask(llUpdateKeyValue("v4095", x, FALSE, ""), "u4096");
        llSay(0, "slv4096 " + llCreateKeyValueSL("w", x));
        llSay(0, "asked");
    }
    dataserver(key id, string data)
    {
        integer i = llListFindList(q, [id]);
        if (i < 0) llSay(0, "unknown|" + data);
        else llSay(0, llList2String(q, i + 1) + " " + (string)llStringLength(data) + " " + llGetSubString(data, 0, 3) + " " + llGetSubString(data, -1, -1));
    }
}
