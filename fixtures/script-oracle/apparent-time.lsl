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

default
{
    state_entry()
    {
        llSay(0, "before");
        llSay(0, "t " + F(osGetApparentTime()));
        llSay(0, "rt " + F(osGetApparentRegionTime()));
        llSay(0, "ts24 " + osGetApparentTimeString(1));
        llSay(0, "ts12 " + osGetApparentTimeString(0));
        llSay(0, "tsneg " + osGetApparentTimeString(-1));
        llSay(0, "rts24 " + osGetApparentRegionTimeString(1));
        llSay(0, "rts12 " + osGetApparentRegionTimeString(0));
        llSay(0, "rtsneg " + osGetApparentRegionTimeString(-1));
    }
}
