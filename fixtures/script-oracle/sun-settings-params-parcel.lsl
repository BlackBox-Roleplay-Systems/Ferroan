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
        llSay(0, "parcel-day-length " + F(osGetSunParam("day_length")));
        llSay(0, "parcel-year-length " + F(osGetSunParam("year_length")));
        llSay(0, "parcel-day-night-offset " + F(osGetSunParam("day_night_offset")));
        llSay(0, "parcel-update-interval " + F(osGetSunParam("update_interval")));
        llSay(0, "parcel-day-time-scale " + F(osGetSunParam("day_time_sun_hour_scale")));
        llSay(0, "parcel-unknown-name " + F(osGetSunParam("no-such-parameter")));
        llSay(0, "parcel-upper-case-name " + F(osGetSunParam("DAY_LENGTH")));
        llSay(0, "parcel-empty-name " + F(osGetSunParam("")));
        llSay(0, "parcel-deprecated-day-length " + F(osSunGetParam("day_length")));
        llSay(0, "parcel-deprecated-year-length " + F(osSunGetParam("year_length")));
        osSetSunParam("day_length", 1000.0);
        llSay(0, "set-sun-param " + F(osGetSunParam("day_length")));
        osSunSetParam("year_length", 500.0);
        llSay(0, "set-sun-param-deprecated " + F(osSunGetParam("year_length")));
    }
}
