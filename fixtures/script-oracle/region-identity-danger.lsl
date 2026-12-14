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
        llSay(0, "danger_other_scripts " + (string)llScriptDanger(<10.0,128.0,0.0>));
        llSay(0, "danger_other_scripts_other_owner " + (string)llScriptDanger(<170.0,128.0,0.0>));
        llSay(0, "danger_no_scripts " + (string)llScriptDanger(<30.0,128.0,0.0>));
        llSay(0, "danger_group_scripts " + (string)llScriptDanger(<50.0,128.0,0.0>));
        llSay(0, "danger_group_scripts_other_group " + (string)llScriptDanger(<70.0,128.0,0.0>));
        llSay(0, "danger_own_parcel " + (string)llScriptDanger(<90.0,128.0,0.0>));
        llSay(0, "danger_damage_parcel " + (string)llScriptDanger(<110.0,128.0,0.0>));
        llSay(0, "danger_no_parcel " + (string)llScriptDanger(<150.0,128.0,0.0>));
    }
}
