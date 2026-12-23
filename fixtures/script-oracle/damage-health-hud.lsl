default
{
    on_damage(integer number)
    {
        llSay(0, "on_damage " + (string)number);
        llAdjustDamage(0, 4.0);
        llSay(0, "adjusted");
    }
    final_damage(integer number)
    {
        llSay(0, "final_damage " + (string)number);
    }
}
