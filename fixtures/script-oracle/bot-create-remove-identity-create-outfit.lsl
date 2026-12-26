string F(float f)
{
    if (f != f) return "nan";
    string s = "+";
    if (f < 0.0)
    {
        s = "-";
        f = -f;
    }
    else if (f == 0.0)
    {
        if (llAtan2(0.0, f) > 1.0) s = "-";
        return s + "0";
    }
    if (f - f != 0.0) return s + "inf";
    integer e = 0;
    while (f >= 2.0)
    {
        f = f / 2.0;
        e = e + 1;
    }
    while (f < 1.0)
    {
        f = f * 2.0;
        e = e - 1;
    }
    return s + (string)((integer)(f * 8388608.0)) + "p" + (string)(e - 23);
}

string V(vector v)
{
    return "<" + F(v.x) + "," + F(v.y) + "," + F(v.z) + ">";
}

string K(key k)
{
    return (string)k;
}

string B(key k)
{
    if (k == NULL_KEY) return "zero";
    return "nonzero";
}

string YN(integer yes)
{
    if (yes) return "yes";
    return "no";
}

string L(list l)
{
    return llDumpList2String(l, ",");
}

default
{
    state_entry()
    {
        key b = botCreateBot("Test", "Bot", "Worn", <128.5, 129.25, 30>, 0);
        llSay(0, "created=" + B(b));
        llSay(0, "is-bot=" + (string)botIsBot(b));
        llSay(0, "owner=" + K(botGetOwner(K(b))));
        llSay(0, "name=" + botGetName(b));
        llSay(0, "pos=" + V(botGetPos(b)));
        list all = botGetAllBotsInRegion();
        list mine = botGetAllMyBotsInRegion();
        llSay(0, "all-count=" + (string)llGetListLength(all));
        llSay(0, "all-has=" + YN(llGetListLength(all) == 1 && llList2String(all, 0) == K(b)));
        llSay(0, "my-count=" + (string)llGetListLength(mine));
        llSay(0, "my-has=" + YN(llGetListLength(mine) == 1 && llList2String(mine, 0) == K(b)));
        llSay(0, "done");
    }
}
