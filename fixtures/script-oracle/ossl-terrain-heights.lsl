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
        llSay(0, "set1 " + (string)osSetTerrainHeight(10, 20, 76.5));
        llSay(0, "get1 " + F(osGetTerrainHeight(10, 20)));
        llSay(0, "set2 " + (string)osSetTerrainHeight(100, 50, -42.25));
        llSay(0, "get2 " + F(osGetTerrainHeight(100, 50)));
        llSay(0, "set3 " + (string)osSetTerrainHeight(200, 100, 0.0));
        llSay(0, "get3 " + F(osGetTerrainHeight(200, 100)));
        llSay(0, "dset " + (string)osTerrainSetHeight(5, 6, 33.25));
        llSay(0, "dget " + F(osTerrainGetHeight(5, 6)));
        llSay(0, "oob-set " + (string)osSetTerrainHeight(256, 0, 1.0));
        llSay(0, "oob-get " + F(osGetTerrainHeight(256, 0)));
        llSay(0, "doob-set " + (string)osTerrainSetHeight(-1, 5, 1.0));
        llSay(0, "doob-get " + F(osTerrainGetHeight(0, 256)));
    }
}
