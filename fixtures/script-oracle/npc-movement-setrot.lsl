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

string R(rotation r)
{
    return "<" + F(r.x) + "," + F(r.y) + "," + F(r.z) + "," + F(r.s) + ">";
}

string SR1(key k)
{
    osNpcSetRot(k, <0, 0.3826834, 0, 0.9238795>);
    return R(osNpcGetRot(k));
}

string SR2(key k)
{
    osNpcSetRot(k, <0, 0, 0.7071068, 0.7071068>);
    return R(osNpcGetRot(k));
}

string SR0(key k)
{
    osNpcSetRot(k, <0, 0, 0, 0.0001>);
    return R(osNpcGetRot(k));
}

default
{
    state_entry()
    {
        llSay(0, "first " + SR1("00000000-0000-0000-0000-000005280a01"));
        llSay(0, "second " + SR2("00000000-0000-0000-0000-000005280a01"));
        llSay(0, "kept-short " + SR0("00000000-0000-0000-0000-000005280a01"));
    }
}
