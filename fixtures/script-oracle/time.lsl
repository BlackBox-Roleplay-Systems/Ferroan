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
        llListen(7, "", NULL_KEY, "");
        llSay(0, "live-ts " + llGetTimestamp());
        llSay(0, "live-date " + llGetDate());
        llSay(0, "live-gmt " + F(llGetGMTclock()));
        llSay(0, "live-unix " + (string)llGetUnixTime());
        llSay(0, "entry " + F(llGetTime()));
    }
    listen(integer channel, string name, key id, string message)
    {
        if (message == "r")
        {
            llSay(0, "read " + F(llGetTime()));
        }
        else if (message == "x")
        {
            llResetTime();
            llSay(0, "reset");
        }
        else if (message == "g")
        {
            llSay(0, "gar " + F(llGetAndResetTime()));
        }
        else
        {
            llSay(0, message + " " + F(llGetWallclock()));
        }
    }
}
