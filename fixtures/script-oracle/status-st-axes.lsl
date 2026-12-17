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
        llSetStatus(2, TRUE);
        llSay(0, "st-axes x on " + (string)llGetStatus(2));
        llSetStatus(2, FALSE);
        llSay(0, "st-axes x off " + (string)llGetStatus(2));
        llSetStatus(4, TRUE);
        llSay(0, "st-axes y on " + (string)llGetStatus(4));
        llSetStatus(4, FALSE);
        llSay(0, "st-axes y off " + (string)llGetStatus(4));
        llSetStatus(8, TRUE);
        llSay(0, "st-axes z on " + (string)llGetStatus(8));
        llSetStatus(8, FALSE);
        llSay(0, "st-axes z off " + (string)llGetStatus(8));
        llSetStatus(14, TRUE);
        llSay(0, "st-axes all on " + (string)llGetStatus(2) + " " + (string)llGetStatus(4) + " " + (string)llGetStatus(8));
        llSay(0, "st-axes word " + (string)llGetStatus(14));
        llSetStatus(14, FALSE);
        llSay(0, "st-axes all off " + (string)llGetStatus(2) + " " + (string)llGetStatus(4) + " " + (string)llGetStatus(8));
    }
}
