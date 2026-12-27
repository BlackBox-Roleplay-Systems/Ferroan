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
        llSay(0, "wind_center " + V(llWind(<0.0,0.0,0.0>)));
        llSay(0, "wind_on_centre " + V(llWind(<6.0,0.0,0.0>)));
        llSay(0, "wind_in_falloff " + V(llWind(<10.0,0.0,0.0>)));
        llSay(0, "wind_on_radius " + V(llWind(<-6.0,0.0,0.0>)));
        llSay(0, "wind_off_region " + V(llWind(<-500.0,500.0,0.0>)));
        llSay(0, "cloud_center " + F(llCloud(<0.0,0.0,0.0>)));
        llSay(0, "cloud_on_centre " + F(llCloud(<6.0,0.0,0.0>)));
        llSay(0, "cloud_off_region " + F(llCloud(<-500.0,500.0,0.0>)));
    }
}
