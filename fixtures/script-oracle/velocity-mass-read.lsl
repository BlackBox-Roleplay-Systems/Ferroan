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
        llSay(0, "vel " + V(llGetVel()));
        llSay(0, "omega " + V(llGetOmega()));
        llSay(0, "mass " + F(llGetMass()));
        llSay(0, "mks " + F(llGetMassMKS()));
        llSay(0, "energy " + F(llGetEnergy()));
        llSay(0, "com " + V(llGetCenterOfMass()));
        llSay(0, "om-root " + F(llGetObjectMass("00000000-0000-0000-0000-000000001111")));
        llSay(0, "om-child " + F(llGetObjectMass("00000000-0000-0000-0000-000000004444")));
        llSay(0, "om-bad " + F(llGetObjectMass("not-a-key")));
        llSay(0, "om-nil " + F(llGetObjectMass("00000000-0000-0000-0000-000000000000")));
    }
}
