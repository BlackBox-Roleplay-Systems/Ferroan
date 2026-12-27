default
{
    state_entry()
    {
        llSay(0, "r1 " + (string)(llGetForce() == <0.0,0.0,0.0>));
        llSay(0, "r2 " + (string)(llGetTorque() == <0.0,0.0,0.0>));
        llSetForce(<10.0,0.0,0.0>, 0);
        llSay(0, "f1");
        llSay(0, "r3 " + (string)(llGetForce() == <10.0,0.0,0.0>));
        llSetForce(<0.0,-2.5,0.0>, 1);
        llSay(0, "f2");
        llSay(0, "r4 " + (string)(llGetForce() == <0.0,-2.5,0.0>));
        llSetForce(<0.0,0.0,0.0>, 0);
        llSay(0, "f3");
        llSetTorque(<0.0,0.0,3.25>, 0);
        llSay(0, "t1");
        llSay(0, "r5 " + (string)(llGetTorque() == <0.0,0.0,3.25>));
        llSetTorque(<0.0,0.0,0.0>, 1);
        llSay(0, "t2");
        llSetForceAndTorque(<1.0,2.0,3.0>, <0.5,-0.5,0.25>, 0);
        llSay(0, "p1");
        llSay(0, "r6 " + (string)(llGetForce() == <1.0,2.0,3.0>));
        llSay(0, "r7 " + (string)(llGetTorque() == <0.5,-0.5,0.25>));
        llApplyImpulse(<5.0,0.0,0.0>, 0);
        llSay(0, "i1");
        llApplyImpulse(<0.0,0.0,7.5>, 1);
        llSay(0, "i2");
        llApplyImpulse(<30000.0,0.0,0.0>, 0);
        llSay(0, "i3");
        llApplyImpulse(<llSqrt(-1.0),0.0,0.0>, 0);
        llSay(0, "i4");
        llApplyRotationalImpulse(<0.0,0.0,1.0>, 0);
        llSay(0, "a1");
        llApplyRotationalImpulse(<llSqrt(-1.0),0.0,0.0>, 0);
        llSay(0, "a2");
    }
}
