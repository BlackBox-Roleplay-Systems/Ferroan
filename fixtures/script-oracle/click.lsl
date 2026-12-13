default
{
    state_entry()
    {
        llSetClickAction(CLICK_ACTION_NONE);
        llSay(0, "click_none");
        llSetClickAction(CLICK_ACTION_SIT);
        llSay(0, "click_sit");
        llSetClickAction(CLICK_ACTION_BUY);
        llSay(0, "click_buy");
        llSetClickAction(CLICK_ACTION_PAY);
        llSay(0, "click_pay");
        llSetClickAction(CLICK_ACTION_OPEN);
        llSay(0, "click_open");
        llSetClickAction(CLICK_ACTION_PLAY);
        llSay(0, "click_play");
        llSetClickAction(CLICK_ACTION_OPEN_MEDIA);
        llSay(0, "click_open_media");
        llSetClickAction(CLICK_ACTION_ZOOM);
        llSay(0, "click_zoom");
        llSetClickAction(CLICK_ACTION_DISABLED);
        llSay(0, "click_disabled");
        llSetClickAction(CLICK_ACTION_IGNORE);
        llSay(0, "click_ignore");
    }
}
