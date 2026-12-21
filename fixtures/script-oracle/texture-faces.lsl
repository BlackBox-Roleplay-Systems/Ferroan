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

string TG(string tex, integer face)
{
    llSetTexture(tex, face);
    return llGetTexture(face);
}

string TS(float u, float v, integer face)
{
    llScaleTexture(u, v, face);
    return V(llGetTextureScale(face));
}

string TO(float u, float v, integer face)
{
    llOffsetTexture(u, v, face);
    return V(llGetTextureOffset(face));
}

string TR(float rot, integer face)
{
    llRotateTexture(rot, face);
    return F(llGetTextureRot(face));
}

string GSC(integer face)
{
    return V(llGetTextureScale(face));
}

string GSR(integer face)
{
    return F(llGetTextureRot(face));
}

string LT(integer link, string tex, integer face)
{
    llSetLinkTexture(link, tex, face);
    return llGetTexture(face);
}

string TA(integer mode, integer face, integer sx, integer sy, float st, float ln, float rt)
{
    llSetTextureAnim(mode, face, sx, sy, st, ln, rt);
    return "done";
}

default
{
    state_entry()
    {
        llSay(0, "scale0 " + TS(2.0, 3.0, 0));
        llSay(0, "scale1 " + TS(4.0, 5.0, 1));
        llSay(0, "scale-past " + GSC(6));
        llSay(0, "scale-allsides-read0 " + GSC(ALL_SIDES));
        llSay(0, "scale-allsides " + TS(9.0, 9.0, ALL_SIDES));
        llSay(0, "scale-allsides-read3 " + GSC(3));
        llSay(0, "offset0 " + TO(0.5, 0.25, 0));
        llSay(0, "rot0 " + TR(1.5707964, 0));
        llSay(0, "rot-past " + GSR(6));
    }
}
