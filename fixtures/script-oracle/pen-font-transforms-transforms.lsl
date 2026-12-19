default
{
    state_entry()
    {
        llSay(0, "reset " + osDrawResetTransform(""));
        llSay(0, "reset-carried " + osDrawResetTransform("base "));
        llSay(0, "rot-pin " + osDrawRotationTransform("", 90.0));
        llSay(0, "rot-carried " + osDrawRotationTransform("r ", 45.0));
        llSay(0, "rot-fraction " + osDrawRotationTransform("", 2.5));
        llSay(0, "rot-negative " + osDrawRotationTransform("", -1.25));
        llSay(0, "rot-scientific " + osDrawRotationTransform("", 1e9));
        llSay(0, "rot-negzero " + osDrawRotationTransform("", -0.0));
        llSay(0, "scale " + osDrawScaleTransform("s ", 2.0, 3.0));
        llSay(0, "scale-fraction " + osDrawScaleTransform("", 0.5, 1.25));
        llSay(0, "trans " + osDrawTranslationTransform("t ", 4.0, 5.0));
        llSay(0, "trans-negative " + osDrawTranslationTransform("", -2.5, 7.0));
        llSay(0, "chain " + osDrawTranslationTransform(osDrawScaleTransform(osDrawRotationTransform(osDrawResetTransform(""), 90.0), 2.0, 3.0), 4.0, 5.0));
    }
}
