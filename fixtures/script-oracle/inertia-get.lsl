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

string G()
{
    list L = osGetInertiaData();
    return (string)llGetListLength(L)
         + " " + (string)llGetListEntryType(L, 0)
         + " " + (string)llGetListEntryType(L, 1)
         + " " + (string)llGetListEntryType(L, 2)
         + " " + (string)llGetListEntryType(L, 3)
         + " " + F(llList2Float(L, 0))
         + " " + V(llList2Vector(L, 1))
         + " " + V(llList2Vector(L, 2))
         + " " + F(llRot2Angle(llList2Rot(L, 3)));
}

default
{
    state_entry()
    {
        llSay(0, "initial " + G());
    }
}
