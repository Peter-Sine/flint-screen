use super::Texts;

pub static TEXTS: Texts = Texts {
    language: "English",

    tools: [
        "Select",
        "Arrow",
        "Curve",
        "Shape",
        "Highlight",
        "Text",
        "Step",
        "Pixelate",
        "Crop",
    ],
    arrows: ["Tapered", "Classic", "Open", "Double", "Dot start", "Line"],
    shapes: ["Rectangle", "Rounded", "Ellipse", "Diamond", "Triangle"],
    lines: ["Solid", "Dashed", "Dotted"],
    shape_fills: ["Outline", "Tinted", "Filled"],
    text_fills: ["Halo", "Light box", "Color box"],
    colors: ["Red", "Yellow", "Green", "Blue", "Black"],
    widths: ["Hairline", "Thin", "Medium", "Thick", "Heavy"],
    sizes: ["Tiny", "Small", "Medium", "Large", "Huge"],
    kind: "Type",
    line: "Line",
    fill: "Fill",
    width: "Width",
    size: "Size",
    opacity: "Opacity",
    color: "Color",
    delete: "Delete",
    duplicate: "Duplicate",

    save: "Save as…",
    done: "Copy and close",
    on_clipboard: "On the clipboard",
    tip_step: "Step (N). Double-click one to change its number",
    tip_style: "Type, line, width and opacity",
    tip_undo: "Undo (Ctrl+Z)",
    tip_redo: "Redo (Ctrl+Y)",
    tip_save: "Save as a file (Ctrl+S)",
    tip_done: "Enter",
    copied: "Copied",
    not_copied: "Not copied",
    clipboard_busy: "Another program is using the clipboard. Press Ctrl+C to try again.",
    saved_it: "Saved",
    saved: |file| format!("Saved to {file}"),
    not_saved: |why| format!("Not saved: {why}"),

    recent: "Recent",
    click_to_copy: "Click to copy",
    open_folder: "Open folder",
    undo_delete: "Undo delete",
    copy: "Copy",
    edit: "Edit",
    open: "Open",
    none_yet: |key| format!("No screenshots yet. Press {key} to take one."),
    none_left: "Nothing left. Ctrl+Z brings back the last one deleted.",
    yesterday: |time| format!("Yesterday {time}"),
    months: [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ],

    picture: "Picture",
    video: "Video",
    record: "Record",
    stop: "Stop",
    pause: "Pause",
    go_on: "Go on",
    off: "Off",
    starting: "Starting…",
    paused: "Paused",
    saving: "Saving…",
    play: "Play",
    megabytes: |n| format!("{n} MB"),
    computer_sound: "Computer sound",
    microphone: "Microphone",
    is_on: "on",
    is_off: "off",
    tip_cancel: "Cancel (Esc)",
    mic_used: |name| format!("Using {name}"),
    mic_missing: "No microphone found",
    mic_blocked: "Windows settings don't allow using the microphone",
    bar_hidden: "This bar is not in the video",
    no_video: |why| format!("Nothing could be recorded. {why}"),
    video_cut: |why| format!("The recording ended early, but is saved up to there. {why}"),
    video_rescued: "A recording that was interrupted is saved with the recent ones.",

    record_video: "Record video…",
    stop_recording: "Stop recording",
    smooth_video: "Smoother video (60 pictures a second)",
    tray_recording: |key| format!("FlintScreen is recording. {key} or a click here stops it"),
    capture: "Capture",
    change_shortcut: "Change shortcut…",
    choose_language: "Language",
    like_windows: "Same as Windows",
    start_with_windows: "Start with Windows",
    exit: "Exit",
    tray: |key| format!("FlintScreen: {key} to capture"),
    tray_with_recent: |key| format!("FlintScreen: {key} to capture, {key} twice for recent ones"),
    ready: |key| format!("Ready. Press {key} to take a screenshot, twice for recent ones."),
    update_to: |version| format!("Update to {version}"),
    update_ready: |version| {
        format!("FlintScreen {version} is available. Right-click this icon to update.")
    },
    updating: |version| format!("Updating to {version}…"),
    updated: |version| format!("FlintScreen is now version {version}."),
    up_to_date: |version| format!("FlintScreen {version} is the newest version."),
    update_failed: "The update could not be downloaded, and nothing was changed. Check your \
                    internet connection and try again.",
    update_damaged: "The download arrived damaged, so it was not used, and nothing was changed. \
                     Try again later.",
    check_updates: "Check for updates daily",
    no_capture: "The screen could not be captured.",
    no_copy: "That could not be copied.",
    no_open: "That could not be opened.",

    press_shortcut: "Press the new capture shortcut",
    esc_keeps: |key| format!("Now: {key}. Esc keeps it."),
    esc_cancels: "Esc cancels.",
    add_modifier: "Add Ctrl, Alt or Win to that key.",
    shortcut_taken: |key| format!("Another program uses {key}. Try another."),
    using_other: |want, now| {
        format!(
            "{want} belongs to another program. Using {now} for now. FlintScreen takes it over as \
             soon as it is free."
        )
    },
    using_none: |want| {
        format!(
            "{want} belongs to another program. Use the tray icon for now. FlintScreen takes it \
             over as soon as it is free."
        )
    },
    take_prtsc: "Use PrtSc instead of Snipping Tool",
    prtsc_for_us: "Use PrtSc for FlintScreen instead of Windows' Snipping Tool.\n\
                   Win+Shift+S still opens Snipping Tool.",
    prtsc_not_ours: |now| {
        format!(
            "PrtSc opens Windows' Snipping Tool. Click here to use it for FlintScreen. Until then, \
             press {now}."
        )
    },
    key_space: "Space",
    key_other: |n| format!("key {n}"),

    install: |version, dir| {
        format!(
            "Install FlintScreen {version}?\n\nIt goes in {dir} and starts with Windows, which you \
             can turn off in its tray menu."
        )
    },
    data_comes: "Your settings, recent screenshots and videos come along.",
    renamed: |version| {
        format!(
            "Flint is now called FlintScreen. Update to {version}?\n\nYour settings and recent \
             screenshots move along, and the old version is removed."
        )
    },
    update: |version| format!("Update FlintScreen to {version}?"),
    update_from: |from, to| format!("Update FlintScreen {from} to {to}?"),
    again: |version| format!("FlintScreen {version} is already installed. Install it again?"),
    go_back: |now, to| format!("FlintScreen {now} is installed, which is newer. Go back to {to}?"),
    data_stays: "Settings, recent screenshots and videos stay.",
    setup_unreadable: |why| format!("Setup can't be read. {why}"),
    install_failed: |why| format!("FlintScreen could not be installed. {why}"),
    data_failed: |dir, why| {
        format!(
            "FlintScreen is installed, but not everything could be brought over from {dir}. {why}"
        )
    },
    start_failed: |why| format!("FlintScreen is installed but did not start. {why}"),
    register_failed: "FlintScreen is installed, but could not be added to the Start menu or the \
                      list of installed apps.",
    shortcut_info: "Take a screenshot",
    not_installed: "This copy of FlintScreen is not installed, so there is nothing to uninstall. \
                    Its files can simply be deleted.",
    uninstall: "Uninstall FlintScreen?",
    erase: "Also delete your FlintScreen settings, recent screenshots and videos?\n\nThis can't be \
            undone.",
    delete_failed: |file, why| format!("{file} could not be deleted. {why}"),
    uninstalled: "FlintScreen is uninstalled.",
    still_running: "FlintScreen is still running. Exit it from its tray icon, then try again.",
    no_folder: |why| format!("Windows did not say where programs go. {why}"),
};
