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

string Q(rotation q)
{
    return "<" + F(q.x) + "," + F(q.y) + "," + F(q.z) + "," + F(q.s) + ">";
}

default
{
    at_target(integer tnum, vector targetpos, vector ourpos)
    {
        llSay(0, "at " + (string)tnum + " " + V(targetpos) + " " + V(ourpos));
    }
    not_at_target()
    {
        llSay(0, "notat");
    }
    at_rot_target(integer thandle, rotation targetrot, rotation ourrot)
    {
        llSay(0, "atrot " + (string)thandle + " " + Q(targetrot) + " " + Q(ourrot));
    }
    not_at_rot_target()
    {
        llSay(0, "notatrot");
    }

    state_entry()
    {
        integer e1 = llTarget(<100.0,100.0,20.0>, llPow(0.0,-1.0));
        integer e2 = llTarget(<llSqrt(-1.0),100.0,20.0>, 2.0);
        integer e3 = llTarget(<100.0,100.0,20.0>, llSqrt(-1.0));
        integer e4 = llTarget(<100.0,100.0,20.0>, -2.0);
        integer e5 = llTarget(<100.0,100.0,20.0>, 0.0);
        integer e6 = llRotTarget(<0.0,0.0,0.0,1.0>, llPow(0.0,-1.0));
        integer e7 = llRotTarget(<0.0,0.0,0.0,1.0>, -2.0);
        integer e8 = llRotTarget(<0.0,0.0,0.0,1.0>, llSqrt(-1.0));
        llSay(0, "reg " + (string)e1 + " " + (string)e2 + " " + (string)e3 + " " + (string)e4
            + " " + (string)e5 + " " + (string)e6 + " " + (string)e7 + " " + (string)e8);
    }
}
