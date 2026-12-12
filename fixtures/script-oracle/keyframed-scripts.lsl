// == both_default ==
default
{
    state_entry()
    {
        llSetKeyframedMotion([<1,0,0>, <0,0,2,0>, 1.0, <2,0,0>, <0,0,1,0>, 2.5], []);
        llSay(0, "both_default");
    }
}
// == loop_translation ==
default
{
    state_entry()
    {
        llSetKeyframedMotion([<1,0,0>, 1.0, <2,0,0>, 2.5], [KFM_MODE, KFM_LOOP, KFM_DATA, KFM_TRANSLATION]);
        llSay(0, "loop_translation");
    }
}
// == pingpong_both ==
default
{
    state_entry()
    {
        llSetKeyframedMotion([<1,0,0>, <0,0,2,0>, 1.0, <2,0,0>, <0,0,1,0>, 2.5], [KFM_MODE, KFM_PING_PONG]);
        llSay(0, "pingpong_both");
    }
}
// == reverse_translation ==
default
{
    state_entry()
    {
        llSetKeyframedMotion([<1,0,0>, 1.0, <2,0,0>, 2.5], [KFM_MODE, KFM_REVERSE, KFM_DATA, KFM_TRANSLATION]);
        llSay(0, "reverse_translation");
    }
}
// == forward_explicit ==
default
{
    state_entry()
    {
        llSetKeyframedMotion([<1,0,0>, <0,0,2,0>, 1.0, <2,0,0>, <0,0,1,0>, 2.5], [KFM_MODE, KFM_FORWARD]);
        llSay(0, "forward_explicit");
    }
}
// == mode_unknown ==
default
{
    state_entry()
    {
        llSetKeyframedMotion([<1,0,0>, <0,0,2,0>, 1.0, <2,0,0>, <0,0,1,0>, 2.5], [KFM_MODE, 9]);
        llSay(0, "mode_unknown");
    }
}
// == rotation_only ==
default
{
    state_entry()
    {
        llSetKeyframedMotion([<0,0,2,0>, 1.0, <0,0,1,0>, 2.5], [KFM_DATA, KFM_ROTATION]);
        llSay(0, "rotation_only");
    }
}
// == zero_rotation ==
default
{
    state_entry()
    {
        llSetKeyframedMotion([<0,0,0,0>, 1.0], [KFM_DATA, KFM_ROTATION]);
        llSay(0, "zero_rotation");
    }
}
// == nan_rotation ==
default
{
    state_entry()
    {
        llSetKeyframedMotion([<1e38*1e38-1e38*1e38,0,0,0>, 1.0], [KFM_DATA, KFM_ROTATION]);
        llSay(0, "nan_rotation");
    }
}
// == overflow_rotation ==
default
{
    state_entry()
    {
        llSetKeyframedMotion([<1e30*1.0,0,0,0>, 1.0], [KFM_DATA, KFM_ROTATION]);
        llSay(0, "overflow_rotation");
    }
}
// == data_both ==
default
{
    state_entry()
    {
        llSetKeyframedMotion([<1,0,0>, <0,0,2,0>, 1.0, <2,0,0>, <0,0,1,0>, 2.5], [KFM_DATA, 3]);
        llSay(0, "data_both");
    }
}
// == data_none ==
default
{
    state_entry()
    {
        llSetKeyframedMotion([<1,0,0>, <0,0,2,0>, 1.0, <2,0,0>, <0,0,1,0>, 2.5], [KFM_DATA, 0]);
        llSay(0, "data_none");
    }
}
// == option_truncated ==
default
{
    state_entry()
    {
        llSetKeyframedMotion([<1,0,0>, <0,0,2,0>, 1.0, <2,0,0>, <0,0,1,0>, 2.5], [KFM_MODE]);
        llSay(0, "option_truncated");
    }
}
// == command_without_motion ==
default
{
    state_entry()
    {
        llSetKeyframedMotion([], []); llSetKeyframedMotion([], [KFM_COMMAND, KFM_CMD_PLAY]);
        llSay(0, "command_without_motion");
    }
}
// == command_unknown ==
default
{
    state_entry()
    {
        llSetKeyframedMotion([], []); llSetKeyframedMotion([], [KFM_COMMAND, 7]);
        llSay(0, "command_unknown");
    }
}
// == cmd_pause ==
default
{
    state_entry()
    {
        llSetKeyframedMotion([<1,0,0>, <0,0,2,0>, 1.0, <2,0,0>, <0,0,1,0>, 2.5], []); llSetKeyframedMotion([], [KFM_COMMAND, KFM_CMD_PAUSE]);
        llSay(0, "cmd_pause");
    }
}
// == cmd_play ==
default
{
    state_entry()
    {
        llSetKeyframedMotion([<1,0,0>, <0,0,2,0>, 1.0, <2,0,0>, <0,0,1,0>, 2.5], []); llSetKeyframedMotion([], [KFM_COMMAND, KFM_CMD_PLAY]);
        llSay(0, "cmd_play");
    }
}
// == cmd_stop ==
default
{
    state_entry()
    {
        llSetKeyframedMotion([<1,0,0>, <0,0,2,0>, 1.0, <2,0,0>, <0,0,1,0>, 2.5], []); llSetKeyframedMotion([], [KFM_COMMAND, KFM_CMD_STOP]);
        llSay(0, "cmd_stop");
    }
}
// == empty_stops_and_clears ==
default
{
    state_entry()
    {
        llSetKeyframedMotion([<1,0,0>, <0,0,2,0>, 1.0, <2,0,0>, <0,0,1,0>, 2.5], []); llSetKeyframedMotion([], []);
        llSay(0, "empty_stops_and_clears");
    }
}
// == empty_with_options ==
default
{
    state_entry()
    {
        llSetKeyframedMotion([], [KFM_DATA, KFM_TRANSLATION]);
        llSay(0, "empty_with_options");
    }
}
// == play_after_empty ==
default
{
    state_entry()
    {
        llSetKeyframedMotion([], [KFM_DATA, KFM_TRANSLATION]); llSetKeyframedMotion([], [KFM_COMMAND, KFM_CMD_PLAY]);
        llSay(0, "play_after_empty");
    }
}
// == frames_shorter_than_stride ==
default
{
    state_entry()
    {
        llSetKeyframedMotion([<1,0,0>], [KFM_DATA, KFM_TRANSLATION]);
        llSay(0, "frames_shorter_than_stride");
    }
}
// == frames_wrong_kinds ==
default
{
    state_entry()
    {
        llSetKeyframedMotion([1.0, 2.0, 3.0, 4.0], [KFM_DATA, KFM_TRANSLATION]);
        llSay(0, "frames_wrong_kinds");
    }
}
// == second_replaces_first ==
default
{
    state_entry()
    {
        llSetKeyframedMotion([<1,0,0>, <0,0,2,0>, 1.0, <2,0,0>, <0,0,1,0>, 2.5], []); llSetKeyframedMotion([<1,0,0>, 1.0, <2,0,0>, 2.5], [KFM_DATA, KFM_TRANSLATION]);
        llSay(0, "second_replaces_first");
    }
}
// == pause_then_stop ==
default
{
    state_entry()
    {
        llSetKeyframedMotion([<1,0,0>, <0,0,2,0>, 1.0, <2,0,0>, <0,0,1,0>, 2.5], []); llSetKeyframedMotion([], [KFM_COMMAND, KFM_CMD_PAUSE]); llSetKeyframedMotion([], [KFM_COMMAND, KFM_CMD_STOP]);
        llSay(0, "pause_then_stop");
    }
}
