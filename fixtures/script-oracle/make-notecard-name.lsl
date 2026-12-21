default
{
    state_entry()
    {
        osMakeNotecard("made", "already here");
        osMakeNotecard("made", "one");
        osMakeNotecard("made", ["two"]);
        llSay(0, "done");
    }
}
