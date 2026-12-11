import QtQuick

// The theme's host-controlled inputs, bound once per window: the two
// accessibility choices and the wallpaper's tone. An application's appearance
// adapter follows the suite's look (the appearance and palette files,
// `celestina-settings`) on a worker and queues its values; the window hands
// them here, and every token that reads `CelestinaTheme.reducedMotion`,
// `CelestinaTheme.textScale` or `CelestinaTheme.wallpaperTone` follows. It
// takes values, never a controller, and draws nothing.
QtObject {
    id: appearance

    required property bool reducedMotion
    required property real textScale
    // `CelestinaTheme.clear` is no tone.
    property color wallpaperTone: CelestinaTheme.clear

    readonly property Binding motionBinding: Binding {
        target: CelestinaTheme
        property: "reducedMotion"
        value: appearance.reducedMotion
    }

    readonly property Binding scaleBinding: Binding {
        target: CelestinaTheme
        property: "textScale"
        value: appearance.textScale
    }

    readonly property Binding toneBinding: Binding {
        target: CelestinaTheme
        property: "wallpaperTone"
        value: appearance.wallpaperTone
    }
}
