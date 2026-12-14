default
{
    state_entry()
    {
        osMakeNotecard("mixed", ["a", 1, -2, 2.5, <1.0, 2.0, 3.0>, <0.0, 0.0, 0.0, 1.0>, (key)"00000000-0000-4000-8000-000000000001"]);
        llSay(0, "done");
    }
}
