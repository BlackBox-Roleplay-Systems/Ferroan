default
{
    state_entry()
    {
        llSay(0, "num_all " + "[" + (string)llGetInventoryNumber(-1) + "]");
        llSay(0, "num_texture " + "[" + (string)llGetInventoryNumber(0) + "]");
        llSay(0, "num_sound " + "[" + (string)llGetInventoryNumber(1) + "]");
        llSay(0, "num_landmark " + "[" + (string)llGetInventoryNumber(3) + "]");
        llSay(0, "num_object " + "[" + (string)llGetInventoryNumber(6) + "]");
        llSay(0, "num_notecard " + "[" + (string)llGetInventoryNumber(7) + "]");
        llSay(0, "num_script " + "[" + (string)llGetInventoryNumber(10) + "]");
        llSay(0, "num_animation " + "[" + (string)llGetInventoryNumber(20) + "]");
        llSay(0, "num_clothing " + "[" + (string)llGetInventoryNumber(5) + "]");
        llSay(0, "num_missing_type " + "[" + (string)llGetInventoryNumber(999) + "]");
        llSay(0, "name_tex_0 " + "[" + llGetInventoryName(0, 0) + "]");
        llSay(0, "name_tex_1 " + "[" + llGetInventoryName(0, 1) + "]");
        llSay(0, "name_tex_2 " + "[" + llGetInventoryName(0, 2) + "]");
        llSay(0, "name_tex_3 " + "[" + llGetInventoryName(0, 3) + "]");
        llSay(0, "name_tex_4 " + "[" + llGetInventoryName(0, 4) + "]");
        llSay(0, "name_tex_5 " + "[" + llGetInventoryName(0, 5) + "]");
        llSay(0, "name_tex_6 " + "[" + llGetInventoryName(0, 6) + "]");
        llSay(0, "name_tex_past " + "[" + llGetInventoryName(0, 7) + "]");
        llSay(0, "name_tex_99 " + "[" + llGetInventoryName(0, 99) + "]");
        llSay(0, "name_tex_neg " + "[" + llGetInventoryName(0, -1) + "]");
        llSay(0, "name_all_first " + "[" + llGetInventoryName(-1, 0) + "]");
        llSay(0, "name_all_last " + "[" + llGetInventoryName(-1, 12) + "]");
        llSay(0, "name_notecard " + "[" + llGetInventoryName(7, 0) + "]");
        llSay(0, "name_missing_type " + "[" + llGetInventoryName(5, 0) + "]");
        llSay(0, "type_texture " + "[" + (string)llGetInventoryType("a") + "]");
        llSay(0, "type_sound " + "[" + (string)llGetInventoryType("Q447Snd") + "]");
        llSay(0, "type_landmark " + "[" + (string)llGetInventoryType("Q447Land") + "]");
        llSay(0, "type_object " + "[" + (string)llGetInventoryType("Q447Mask") + "]");
        llSay(0, "type_notecard " + "[" + (string)llGetInventoryType("Q447Card") + "]");
        llSay(0, "type_script " + "[" + (string)llGetInventoryType("script1") + "]");
        llSay(0, "type_animation " + "[" + (string)llGetInventoryType("Q447Anim") + "]");
        llSay(0, "type_missing " + "[" + (string)llGetInventoryType("Q447Nope") + "]");
        llSay(0, "type_exact_case " + "[" + (string)llGetInventoryType("A") + "]");
        llSay(0, "key_script " + "[" + (string)llGetInventoryKey("script1") + "]");
        llSay(0, "key_notecard " + "[" + (string)llGetInventoryKey("Q447Card") + "]");
        llSay(0, "key_nocopy " + "[" + (string)llGetInventoryKey("Q447Snd") + "]");
        llSay(0, "key_mask_item " + "[" + (string)llGetInventoryKey("Q447Mask") + "]");
        llSay(0, "key_missing " + "[" + (string)llGetInventoryKey("Q447Nope") + "]");
        llSay(0, "creator_card " + "[" + (string)llGetInventoryCreator("Q447Card") + "]");
        llSay(0, "creator_script " + "[" + (string)llGetInventoryCreator("script1") + "]");
        llSay(0, "creator_missing " + "[" + (string)llGetInventoryCreator("Q447Nope") + "]");
        llSay(0, "desc_card " + "[" + llGetInventoryDesc("Q447Card") + "]");
        llSay(0, "desc_sound " + "[" + llGetInventoryDesc("Q447Snd") + "]");
        llSay(0, "desc_script " + "[" + llGetInventoryDesc("script1") + "]");
        llSay(0, "desc_missing " + "[" + llGetInventoryDesc("Q447Nope") + "]");
        llSay(0, "acquire_card " + "[" + llGetInventoryAcquireTime("Q447Card") + "]");
        llSay(0, "acquire_script " + "[" + llGetInventoryAcquireTime("script1") + "]");
        llSay(0, "acquire_missing " + "[" + llGetInventoryAcquireTime("Q447Nope") + "]");
        llSay(0, "mask_base " + "[" + (string)llGetInventoryPermMask("Q447Mask", 0) + "]");
        llSay(0, "mask_current " + "[" + (string)llGetInventoryPermMask("Q447Mask", 1) + "]");
        llSay(0, "mask_group " + "[" + (string)llGetInventoryPermMask("Q447Mask", 2) + "]");
        llSay(0, "mask_everyone " + "[" + (string)llGetInventoryPermMask("Q447Mask", 3) + "]");
        llSay(0, "mask_next " + "[" + (string)llGetInventoryPermMask("Q447Mask", 4) + "]");
        llSay(0, "mask_invalid " + "[" + (string)llGetInventoryPermMask("Q447Mask", 5) + "]");
        llSay(0, "mask_negative " + "[" + (string)llGetInventoryPermMask("Q447Mask", -1) + "]");
        llSay(0, "mask_missing_item " + "[" + (string)llGetInventoryPermMask("Q447Nope", 0) + "]");
    }
}
