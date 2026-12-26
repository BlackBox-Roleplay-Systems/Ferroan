default
{
    on_damage(integer number)
    {
        llSay(0, "on_damage " + (string)number);
        llAdjustDamage(1, 99.0);
        llSay(0, "past-the-end");
        llAdjustDamage(-1, 3.0);
        llSay(0, "negative-index");
    }
    final_damage(integer number)
    {
        llSay(0, "final_damage " + (string)number);
    }
}
