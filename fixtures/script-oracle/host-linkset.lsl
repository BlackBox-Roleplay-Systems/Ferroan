default
{
    state_entry()
    {
        llSetText("child text", <0.25, 0.5, 0.75>, 0.5);
        llSay(0, "host_text");
        llSetTouchText("child touch");
        llSay(0, "host_touch");
        llSetSitText("child sit");
        llSay(0, "host_sit");
        llSetClickAction(CLICK_ACTION_BUY);
        llSay(0, "host_click");
    }
}
