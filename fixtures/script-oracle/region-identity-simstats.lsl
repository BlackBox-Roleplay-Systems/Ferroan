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
        llSay(0, "simstats_negative " + F(llGetSimStats(-1)));
        llSay(0, "simstats_0 " + F(llGetSimStats(0)));
        llSay(0, "simstats_1 " + F(llGetSimStats(1)));
        llSay(0, "simstats_2 " + F(llGetSimStats(2)));
        llSay(0, "simstats_3 " + F(llGetSimStats(3)));
        llSay(0, "simstats_4 " + F(llGetSimStats(4)));
        llSay(0, "simstats_5 " + F(llGetSimStats(5)));
        llSay(0, "simstats_6 " + F(llGetSimStats(6)));
        llSay(0, "simstats_7 " + F(llGetSimStats(7)));
        llSay(0, "simstats_8 " + F(llGetSimStats(8)));
        llSay(0, "simstats_9 " + F(llGetSimStats(9)));
        llSay(0, "simstats_10 " + F(llGetSimStats(10)));
        llSay(0, "simstats_11 " + F(llGetSimStats(11)));
        llSay(0, "simstats_12 " + F(llGetSimStats(12)));
        llSay(0, "simstats_13 " + F(llGetSimStats(13)));
        llSay(0, "simstats_14 " + F(llGetSimStats(14)));
        llSay(0, "simstats_15 " + F(llGetSimStats(15)));
        llSay(0, "simstats_16 " + F(llGetSimStats(16)));
        llSay(0, "simstats_17 " + F(llGetSimStats(17)));
        llSay(0, "simstats_18 " + F(llGetSimStats(18)));
        llSay(0, "simstats_19 " + F(llGetSimStats(19)));
        llSay(0, "simstats_20 " + F(llGetSimStats(20)));
        llSay(0, "simstats_21 " + F(llGetSimStats(21)));
        llSay(0, "simstats_22 " + F(llGetSimStats(22)));
        llSay(0, "simstats_23 " + F(llGetSimStats(23)));
        llSay(0, "simstats_24 " + F(llGetSimStats(24)));
        llSay(0, "simstats_25 " + F(llGetSimStats(25)));
        llSay(0, "simstats_26 " + F(llGetSimStats(26)));
        llSay(0, "simstats_27 " + F(llGetSimStats(27)));
        llSay(0, "simstats_28 " + F(llGetSimStats(28)));
        llSay(0, "simstats_29 " + F(llGetSimStats(29)));
        llSay(0, "simstats_30 " + F(llGetSimStats(30)));
        llSay(0, "simstats_31 " + F(llGetSimStats(31)));
        llSay(0, "simstats_32 " + F(llGetSimStats(32)));
        llSay(0, "simstats_33 " + F(llGetSimStats(33)));
        llSay(0, "simstats_34 " + F(llGetSimStats(34)));
        llSay(0, "simstats_35 " + F(llGetSimStats(35)));
        llSay(0, "simstats_36 " + F(llGetSimStats(36)));
        llSay(0, "simstats_37 " + F(llGetSimStats(37)));
        llSay(0, "simstats_38 " + F(llGetSimStats(38)));
        llSay(0, "simstats_39 " + F(llGetSimStats(39)));
        llSay(0, "simstats_40 " + F(llGetSimStats(40)));
        llSay(0, "simstats_41 " + F(llGetSimStats(41)));
        llSay(0, "simstats_42 " + F(llGetSimStats(42)));
        llSay(0, "simstats_43 " + F(llGetSimStats(43)));
        llSay(0, "simstats_44 " + F(llGetSimStats(44)));
        llSay(0, "simstats_45 " + F(llGetSimStats(45)));
        llSay(0, "simstats_46 " + F(llGetSimStats(46)));
        llSay(0, "simstats_47 " + F(llGetSimStats(47)));
        llSay(0, "simstats_past " + F(llGetSimStats(48)));
    }
}
