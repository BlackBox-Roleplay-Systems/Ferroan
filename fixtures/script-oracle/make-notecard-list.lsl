default
{
    state_entry()
    {
        osMakeNotecard("made", ["first", "second line", ""]);
        llSay(0, "done");
    }
}
