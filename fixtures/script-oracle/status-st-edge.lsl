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
        llSetStatus(128, TRUE);
        llSay(0, "st-edge die " + (string)llGetStatus(128));
        llSetStatus(256, TRUE);
        llSay(0, "st-edge return " + (string)llGetStatus(256));
        llSay(0, "st-edge word " + (string)llGetStatus(384));
        llSetStatus(128, FALSE);
        llSay(0, "st-edge die off " + (string)llGetStatus(128) + " " + (string)llGetStatus(256));
        llSetStatus(256, FALSE);
        llSay(0, "st-edge return off " + (string)llGetStatus(256));
    }
}
