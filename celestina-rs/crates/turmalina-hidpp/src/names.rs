//! Stable English ids for control ids and task ids; the window maps them to copy.
//! Fact: Solaar, lib/logitech_receiver/special_keys.py (CONTROL and Task names).

/// Id of a control by its control id, for the controls of the dumped mouse and keyboard.
/// A keyboard control is named after the task the dump shows on it.
pub fn control_name(cid: u16) -> Option<&'static str> {
    Some(match cid {
        0x50 => "left_click",
        0x51 => "right_click",
        0x52 => "middle",
        0x53 => "back",
        0x56 => "forward",
        0xc3 => "gesture",
        0xc4 => "wheel_mode",
        0xd7 => "virtual_gesture",
        0xc7 => "brightness_down",
        0xc8 => "brightness_up",
        0xe2 => "backlight_down",
        0xe3 => "backlight_up",
        0x103 => "voice_dictation",
        0x108 => "open_emoji_panel",
        0x11c => "mute_microphone",
        0xe4 => "previous",
        0xe5 => "play_pause",
        0xe6 => "next",
        0xe7 => "mute",
        0xe8 => "volume_down",
        0xe9 => "volume_up",
        0x0a => "calculator",
        0x10a => "snipping_tool",
        0xea => "context_menu",
        0x6f => "windows_lock",
        0xd1 => "host_switch_1",
        0xd2 => "host_switch_2",
        0xd3 => "host_switch_3",
        _ => return None,
    })
}
