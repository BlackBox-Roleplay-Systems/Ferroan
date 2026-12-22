// == pose ==
default
{
    state_entry()
    {
        llSay(0, "s pos " + (string)llDetectedPos(0));
        llSay(0, "s vel " + (string)llDetectedVel(0));
        llSay(0, "s grab " + (string)llDetectedGrab(0));
        llSay(0, "s rot " + (string)llDetectedRot(0));
        llSay(0, "s uv " + (string)llDetectedTouchUV(0));
        llSay(0, "s face " + (string)llDetectedTouchFace(0));
        llSay(0, "s tpos " + (string)llDetectedTouchPos(0));
        llSay(0, "s tnormal " + (string)llDetectedTouchNormal(0));
        llSay(0, "s tbinormal " + (string)llDetectedTouchBinormal(0));
        llSay(0, "s st " + (string)llDetectedTouchST(0));    }
    touch_start(integer num_detected)
    {
        llSay(0, "pos " + (string)llDetectedPos(0));
        llSay(0, "vel " + (string)llDetectedVel(0));
        llSay(0, "grab " + (string)llDetectedGrab(0));
        llSay(0, "rot " + (string)llDetectedRot(0));
        llSay(0, "uv " + (string)llDetectedTouchUV(0));
        llSay(0, "face " + (string)llDetectedTouchFace(0));
        llSay(0, "tpos " + (string)llDetectedTouchPos(0));
        llSay(0, "tnormal " + (string)llDetectedTouchNormal(0));
        llSay(0, "tbinormal " + (string)llDetectedTouchBinormal(0));
        llSay(0, "st " + (string)llDetectedTouchST(0));        llSay(0, "far pos " + (string)llDetectedPos(1));
        llSay(0, "far vel " + (string)llDetectedVel(1));
        llSay(0, "far grab " + (string)llDetectedGrab(1));
        llSay(0, "far rot " + (string)llDetectedRot(1));
        llSay(0, "far uv " + (string)llDetectedTouchUV(1));
        llSay(0, "far face " + (string)llDetectedTouchFace(1));
        llSay(0, "far tpos " + (string)llDetectedTouchPos(1));
        llSay(0, "far tnormal " + (string)llDetectedTouchNormal(1));
        llSay(0, "far tbinormal " + (string)llDetectedTouchBinormal(1));
        llSay(0, "far st " + (string)llDetectedTouchST(1));    }
}
// == grab ==
default
{
    touch_start(integer num_detected)
    {
        llSay(0, "tstart");
        llSay(0, "t pos " + (string)llDetectedPos(0));
        llSay(0, "t vel " + (string)llDetectedVel(0));
        llSay(0, "t grab " + (string)llDetectedGrab(0));
        llSay(0, "t rot " + (string)llDetectedRot(0));
        llSay(0, "t uv " + (string)llDetectedTouchUV(0));
        llSay(0, "t face " + (string)llDetectedTouchFace(0));
        llSay(0, "t tpos " + (string)llDetectedTouchPos(0));
        llSay(0, "t tnormal " + (string)llDetectedTouchNormal(0));
        llSay(0, "t tbinormal " + (string)llDetectedTouchBinormal(0));
        llSay(0, "t st " + (string)llDetectedTouchST(0));    }
    touch(integer num_detected)
    {
        llSay(0, "touch");
        llSay(0, "g pos " + (string)llDetectedPos(0));
        llSay(0, "g vel " + (string)llDetectedVel(0));
        llSay(0, "g grab " + (string)llDetectedGrab(0));
        llSay(0, "g rot " + (string)llDetectedRot(0));
        llSay(0, "g uv " + (string)llDetectedTouchUV(0));
        llSay(0, "g face " + (string)llDetectedTouchFace(0));
        llSay(0, "g tpos " + (string)llDetectedTouchPos(0));
        llSay(0, "g tnormal " + (string)llDetectedTouchNormal(0));
        llSay(0, "g tbinormal " + (string)llDetectedTouchBinormal(0));
        llSay(0, "g st " + (string)llDetectedTouchST(0));    }
}
