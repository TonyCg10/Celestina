import QtQuick
import QtTest
import CelestinaStyle

// The wallpaper tone tints two neutral fills, a row and a tonal control under
// the pointer, and nothing else; `CelestinaTheme.clear` is "no tone".
TestCase {
    name: "CelestinaThemeWallpaperTone"

    QtObject {
        id: adapterStub
        // As a bridge hands it over: empty for no tone.
        property string wallpaperTone: ""
        // Any colour that is not a fill, spelled as a bridge spells a tone.
        readonly property string sample: CelestinaDesignTokens.schemeDark.glyphFile.toString()
    }

    Component {
        id: appearanceComponent
        CelestinaAppearance {
            reducedMotion: false
            textScale: 1.0
            wallpaperTone: adapterStub.wallpaperTone || CelestinaTheme.clear
        }
    }

    function cleanup() {
        adapterStub.wallpaperTone = ""
        CelestinaTheme.wallpaperTone = CelestinaTheme.clear
    }

    // A colour as its [alpha, red, green, blue] bytes.
    function bytes(value) {
        return [value.a, value.r, value.g, value.b].map(
                    channel => Math.round(channel * 255))
    }

    function test_no_tone_keeps_the_tokens() {
        const appearance = createTemporaryObject(appearanceComponent, null)
        verify(appearance !== null)
        verify(Qt.colorEqual(CelestinaTheme.contentHover,
                             CelestinaDesignTokens.schemeDark.contentHover))
        verify(Qt.colorEqual(CelestinaTheme.controlHover,
                             CelestinaDesignTokens.schemeDark.controlHover))
    }

    function test_a_tone_tints_the_two_hover_fills() {
        const appearance = createTemporaryObject(appearanceComponent, null)
        verify(appearance !== null)
        adapterStub.wallpaperTone = adapterStub.sample
        const channels = bytes(CelestinaDesignTokens.schemeDark.glyphFile).slice(1)
        // 0.08 and 0.28 of 255.
        compare(bytes(CelestinaTheme.contentHover), [20].concat(channels))
        compare(bytes(CelestinaTheme.controlHover), [71].concat(channels))
    }

    function test_losing_the_tone_restores_the_tokens() {
        const appearance = createTemporaryObject(appearanceComponent, null)
        verify(appearance !== null)
        adapterStub.wallpaperTone = adapterStub.sample
        adapterStub.wallpaperTone = ""
        verify(Qt.colorEqual(CelestinaTheme.contentHover,
                             CelestinaDesignTokens.schemeDark.contentHover))
        verify(Qt.colorEqual(CelestinaTheme.controlHover,
                             CelestinaDesignTokens.schemeDark.controlHover))
    }

    function test_a_tone_touches_nothing_else() {
        const appearance = createTemporaryObject(appearanceComponent, null)
        verify(appearance !== null)
        adapterStub.wallpaperTone = adapterStub.sample
        const untouched = ["pressedWash", "surfaceHover", "accent", "surfaceSelected",
                           "controlFill", "controlPressed", "text", "textMuted"]
        for (const role of untouched) {
            verify(Qt.colorEqual(CelestinaTheme[role],
                                 CelestinaDesignTokens.schemeDark[role]), role)
        }
    }
}
