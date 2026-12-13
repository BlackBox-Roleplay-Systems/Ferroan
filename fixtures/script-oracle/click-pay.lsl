default
{
    state_entry()
    {
        llSetClickAction(CLICK_ACTION_PAY);
        llSay(0, "click_pay_fallback");
    }
}
