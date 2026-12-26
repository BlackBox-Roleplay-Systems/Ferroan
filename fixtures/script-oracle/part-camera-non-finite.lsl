default
{
    state_entry()
    {
        llSay(0, "eye_nan");
        llSetCameraEyeOffset(<llSqrt(-1.0),1.0,2.0>);
        llSay(0, "at_positive_infinity");
        llSetCameraAtOffset(<1.0,llPow(0.0,-1.0),2.0>);
        llSay(0, "child_eye_negative_infinity");
        llSetLinkCamera(2, <llPow(0.0,-1.0) * -1.0,1.0,2.0>, <3.0,4.0,5.0>);
    }
}
