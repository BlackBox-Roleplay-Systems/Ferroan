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

string SrSitRot(rotation r)
{
    return V(llRot2Fwd(r)) + " " + V(llRot2Left(r)) + " " + V(llRot2Up(r));
}

string SrBothRange()
{
    return F(osGetLinkSitActiveRange(1)) + " " + F(osGetLinkSitActiveRange(2));
}

string SrBothStand()
{
    return V(osGetLinkStandTarget(1)) + " " + V(osGetLinkStandTarget(2));
}

string SrRange(float r)
{
    osSetSitActiveRange(r);
    return SrBothRange() + " host " + F(osGetSitActiveRange());
}

string SrStand(vector v)
{
    osSetStandTarget(v);
    return SrBothStand() + " host " + V(osGetStandTarget());
}

string SrLinkRange(integer l, float r)
{
    osSetLinkSitActiveRange(l, r);
    return SrBothRange();
}

string SrLinkStand(integer l, vector v)
{
    osSetLinkStandTarget(l, v);
    return SrBothStand();
}

default
{
    state_entry()
    {
        llSay(0, "sit-pos " + V(osGetSitTargetPos()));
        llSay(0, "sit-rot " + SrSitRot(osGetSitTargetRot()));
        llSay(0, "range " + F(osGetSitActiveRange()));
        llSay(0, "stand " + V(osGetStandTarget()));
        llSay(0, "link-range-0 " + F(osGetLinkSitActiveRange(0)));
        llSay(0, "link-range-1 " + F(osGetLinkSitActiveRange(1)));
        llSay(0, "link-range-2 " + F(osGetLinkSitActiveRange(2)));
        llSay(0, "link-range-3 " + F(osGetLinkSitActiveRange(3)));
        llSay(0, "link-range-set " + F(osGetLinkSitActiveRange(-1)));
        llSay(0, "link-range-others " + F(osGetLinkSitActiveRange(-2)));
        llSay(0, "link-range-children " + F(osGetLinkSitActiveRange(-3)));
        llSay(0, "link-range-this " + F(osGetLinkSitActiveRange(-4)));
        llSay(0, "link-range-negative " + F(osGetLinkSitActiveRange(-9)));
        llSay(0, "link-stand-0 " + V(osGetLinkStandTarget(0)));
        llSay(0, "link-stand-1 " + V(osGetLinkStandTarget(1)));
        llSay(0, "link-stand-2 " + V(osGetLinkStandTarget(2)));
        llSay(0, "link-stand-3 " + V(osGetLinkStandTarget(3)));
        llSay(0, "link-stand-set " + V(osGetLinkStandTarget(-1)));
        llSay(0, "link-stand-others " + V(osGetLinkStandTarget(-2)));
        llSay(0, "link-stand-children " + V(osGetLinkStandTarget(-3)));
        llSay(0, "link-stand-this " + V(osGetLinkStandTarget(-4)));
        llSay(0, "link-stand-negative " + V(osGetLinkStandTarget(-9)));
        llSay(0, "host-range-5 " + SrRange(5.0));
        llSay(0, "host-range-cap " + SrRange(200.0));
        llSay(0, "host-range-cap-exact " + SrRange(128.0));
        llSay(0, "host-range-negative " + SrRange(-3.0));
        llSay(0, "host-range-huge " + SrRange(1.0e30));
        llSay(0, "host-range-nan " + SrRange(llSqrt(-1.0)));
        llSay(0, "host-range-inf " + SrRange(llPow(0.0,-1.0)));
        llSay(0, "host-range-ninf " + SrRange(llLog(0.0)));
        llSay(0, "host-range-zero " + SrRange(0.0));
        llSay(0, "link-range-2 " + SrLinkRange(2, 7.5));
        llSay(0, "link-range-set " + SrLinkRange(-1, 9.25));
        llSay(0, "link-range-others " + SrLinkRange(-2, 11.5));
        llSay(0, "link-range-children " + SrLinkRange(-3, 12.75));
        llSay(0, "link-range-this " + SrLinkRange(-4, 14.25));
        llSay(0, "link-range-0 " + SrLinkRange(0, 16.5));
        llSay(0, "link-range-1 " + SrLinkRange(1, 17.75));
        llSay(0, "link-range-past " + SrLinkRange(3, 18.25));
        llSay(0, "link-range-negative " + SrLinkRange(-9, 19.75));
        llSay(0, "host-stand-offset " + SrStand(<1.5,-2.25,0.75>));
        llSay(0, "host-stand-nan " + SrStand(<llSqrt(-1.0),0.0,0.0>));
        llSay(0, "host-stand-inf " + SrStand(<llPow(0.0,-1.0),llLog(0.0),0.0>));
        llSay(0, "host-stand-zero " + SrStand(<0.0,0.0,0.0>));
        llSay(0, "link-stand-2 " + SrLinkStand(2, <0.125,0.25,-0.5>));
        llSay(0, "link-stand-set " + SrLinkStand(-1, <1.0,2.0,3.0>));
        llSay(0, "link-stand-others " + SrLinkStand(-2, <4.0,5.0,6.0>));
        llSay(0, "link-stand-children " + SrLinkStand(-3, <7.0,8.0,9.0>));
        llSay(0, "link-stand-this " + SrLinkStand(-4, <10.0,11.0,12.0>));
        llSay(0, "link-stand-0 " + SrLinkStand(0, <13.0,14.0,15.0>));
        llSay(0, "link-stand-1 " + SrLinkStand(1, <15.0,16.0,17.0>));
        llSay(0, "link-stand-past " + SrLinkStand(3, <16.0,17.0,18.0>));
        llSay(0, "link-stand-negative " + SrLinkStand(-9, <19.0,20.0,21.0>));
        llSay(0, "done " + "said-everything");
    }
}
