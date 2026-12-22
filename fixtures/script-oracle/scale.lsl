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

string SC(vector v)
{
    llSetScale(v);
    return V(llGetScale());
}

string SF(float f)
{
    return (string)llScaleByFactor(f);
}

string FS(float f)
{
    integer r = llScaleByFactor(f);
    return (string)r + " " + V(llGetScale());
}

string RND_MAX()
{
    llSetScale(<0.75,0.75,0.75>);
    return F(llGetMaxScaleFactor());
}

string RND_MIN()
{
    llSetScale(<1.9,1.9,1.9>);
    return F(llGetMinScaleFactor());
}

string BOUND_UP()
{
    llSetScale(<32.0,1.0,1.0>);
    integer r = llScaleByFactor(2.0);
    return (string)r + " " + V(llGetScale());
}

string BOUND_DOWN()
{
    llSetScale(<1.0,1.0,1.0>);
    integer r = llScaleByFactor(0.01);
    return (string)r + " " + V(llGetScale());
}

default
{
    state_entry()
    {
        llSay(0, "get_initial " + V(llGetScale()));
        llSay(0, "set_roundtrip " + SC(<2.5,-3.25,0.75>));
        llSay(0, "set_identity " + SC(<1.0,1.0,1.0>));
        llSay(0, "set_below_floor " + SC(<0.001,0.0,-1.0>));
        llSay(0, "set_above_ceiling " + SC(<100.0,64.0,255.9>));
        llSay(0, "set_at_bounds " + SC(<0.01,64.0,1.0>));
        llSay(0, "set_nan " + SC(<llSqrt(-1.0),1.0,2.0>));
        llSay(0, "set_inf " + SC(<llPow(0.0,-1.0),1.0,2.0>));
        llSay(0, "factor_max_initial " + F(llGetMaxScaleFactor()));
        llSay(0, "factor_min_initial " + F(llGetMinScaleFactor()));
        llSay(0, "factor_round_max " + RND_MAX());
        llSay(0, "factor_round_min " + RND_MIN());
        llSay(0, "factor_zero " + SF(0.0));
        llSay(0, "factor_negative " + SF(-2.0));
        llSay(0, "factor_too_big " + SF(64.0));
        llSay(0, "factor_group_check " + SF(33.0));
        llSay(0, "factor_success " + FS(0.5));
        llSay(0, "factor_upper_bound " + BOUND_UP());
        llSay(0, "factor_lower_bound " + BOUND_DOWN());
        llSay(0, "factor_offset_last " + FS(3.0));
        llSay(0, "factor_nan " + FS(llSqrt(-1.0)));
    }
}
