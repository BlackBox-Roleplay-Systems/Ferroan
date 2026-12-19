default
{
    state_entry()
    {
        llSay(0, "full " + osSetPenCap(osSetPenColour(osSetPenColor(osSetPenColor(osSetPenSize(osSetFontName(osSetFontSize(osDrawTranslationTransform(osDrawScaleTransform(osDrawRotationTransform(osDrawResetTransform(""), 90.0), 2.0, 3.0), 4.0, 5.0), 24), "Arial"), 3), "Red"), <1.0, 0.0, 0.0>, 0.5), "Green"), "both", "round"));
    }
}
