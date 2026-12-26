default
{
    state_entry()
    {
        llMoveToTarget(<100.0,100.0,20.0>, 2.0);
        llSay(0, "m1");
        llMoveToTarget(<130.0,128.0,40.0>, 1.5);
        llSay(0, "m2");
        llMoveToTarget(<10.0,10.0,10.0>, 0.0);
        llSay(0, "m3");
        llMoveToTarget(<10.0,10.0,10.0>, llSqrt(-1.0));
        llSay(0, "m4");
        llMoveToTarget(<-5.0,300.0,-3.0>, 1.0);
        llSay(0, "m5");
        llMoveToTarget(<50.0,60.0,70.0>, 0.5);
        llSay(0, "m6");
        llStopMoveToTarget();
        llSay(0, "s1");
        llMoveToTarget(<200.0,100.0,30.0>, 1.25);
        llSay(0, "m7");
        llSetHoverHeight(3.0, 0, 1.0);
        llSay(0, "h1");
        llSetHoverHeight(5.0, 1, 2.0);
        llSay(0, "h2");
        llGroundRepel(6.0, 1, 0.7);
        llSay(0, "g1");
        llSetHoverHeight(4.0, 0, 0.5);
        llSay(0, "h3");
        llStopHover();
        llSay(0, "s2");
        llGroundRepel(0.0, 0, 0.0);
        llSay(0, "g2");
        llSetHoverHeight(2.5, 1, 0.9);
        llSay(0, "h4");
        llSetBuoyancy(0.5);
        llSay(0, "b1");
        llSetBuoyancy(-2.0);
        llSay(0, "b2");
        llSetBuoyancy(llSqrt(-1.0));
        llSay(0, "b3");
    }
}
