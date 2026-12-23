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
        llSay(0, "before-is-bot=" + (string)botIsBot("00000000-0000-0000-0000-000005490a01"));
        llSay(0, "before-name=" + botGetName("00000000-0000-0000-0000-000005490a01"));
        botRemoveBot("00000000-0000-0000-0000-000005490a01");
        llSay(0, "after-is-bot=" + (string)botIsBot("00000000-0000-0000-0000-000005490a01"));
        llSay(0, "after-name=" + botGetName("00000000-0000-0000-0000-000005490a01"));
        llSay(0, "after-owner=" + K(botGetOwner("00000000-0000-0000-0000-000005490a01")));
        llSay(0, "after-pos=" + V(botGetPos("00000000-0000-0000-0000-000005490a01")));
        llSay(0, "after-all=" + L(botGetAllBotsInRegion()));
        llSay(0, "after-my=" + L(botGetAllMyBotsInRegion()));
        llSay(0, "done");
    }
}
