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

default
{
    state_entry()
    {
        osNpcGetPos("00000000-0000-0000-0000-000005280a02");
        llSay(0, "ran-getpos");
        osNpcMoveTo("00000000-0000-0000-0000-000005280a02", <140.5, 129.25, 30>);
        llSay(0, "ran-moveto");
        osNpcMoveToTarget("00000000-0000-0000-0000-000005280a02", <140.5, 129.25, 30>, 4);
        llSay(0, "ran-movetotarget");
        osNpcGetRot("00000000-0000-0000-0000-000005280a02");
        llSay(0, "ran-getrot");
        osNpcSetRot("00000000-0000-0000-0000-000005280a02", <0, 0.3826834, 0, 0.9238795>);
        llSay(0, "ran-setrot");
        osNpcStopMoveToTarget("00000000-0000-0000-0000-000005280a02");
        llSay(0, "done");
    }
}
