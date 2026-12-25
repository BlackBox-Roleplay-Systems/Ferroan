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
        integer r1 = llRotTarget(<0.0,0.0,0.0,1.0>, 0.5);
        integer r2 = llRotTarget(<0.0,0.0,1.0,0.0>, 0.5);
        integer r3 = llRotTarget(<0.0,0.0,0.0,1.0>, 0.5);
        integer r4 = llRotTarget(<0.2,0.0,0.0,-0.98>, 0.5);
        llSay(0, "reg " + (string)r1 + " " + (string)r2 + " " + (string)r3 + " " + (string)r4);
        llRotTargetRemove(r3);
        llSay(0, "removed " + (string)r3);
    }
}
