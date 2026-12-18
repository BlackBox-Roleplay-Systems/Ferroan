default
{
    state_entry()
    {
        llSay(0, "before explosion");
        llMakeExplosion(1, 1.0, 1.0, 1.0, 1.0, "t", <1.0, 2.0, 3.0>);
        llSay(0, "after explosion");
        llSay(0, "before fountain");
        llMakeFountain(1, 1.0, 1.0, 1.0, 1.0, 0, "t", <1.0, 2.0, 3.0>, 0.5);
        llSay(0, "after fountain");
        llSay(0, "before smoke");
        llMakeSmoke(1, 1.0, 1.0, 1.0, 1.0, "t", <1.0, 2.0, 3.0>);
        llSay(0, "after smoke");
        llSay(0, "before fire");
        llMakeFire(1, 1.0, 1.0, 1.0, 1.0, "t", <1.0, 2.0, 3.0>);
        llSay(0, "after fire");
        llSay(0, "before primurl");
        llSetPrimURL("http://example.invalid/");
        llSay(0, "after primurl");
        llSay(0, "before refreshprimurl");
        llRefreshPrimURL();
        llSay(0, "after refreshprimurl");
    }
}
