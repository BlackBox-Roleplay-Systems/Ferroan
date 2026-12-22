default
{
    state_entry()
    {
        vector cam_pos;
        rotation cam_rot;
        cam_pos = llGetCameraPos();
        cam_rot = llGetCameraRot();
        llSay(0, "pos " + (string)cam_pos);
        llSay(0, "axis " + (string)llRot2Axis(cam_rot));
        llSay(0, "done");
    }
}
