import QtQuick
import QtTest
import CelestinaStyle

// CelestinaTheme reads every token from the generated CelestinaDesignTokens:
// each scheme role, through the scheme and the flat sys.* property, is the
// generated colour, and the scalars the theme renames are the same numbers.
TestCase {
    name: "CelestinaDesignTokens"

    function test_every_dark_role_is_the_generated_colour() {
        const roles = CelestinaDesignTokens.schemeDarkRoles
        verify(roles.length > 80)
        for (let index = 0; index < roles.length; ++index) {
            const role = roles[index]
            verify(CelestinaDesignTokens.schemeDark[role] !== undefined, role)
            verify(Qt.colorEqual(CelestinaTheme.scheme[role],
                                 CelestinaDesignTokens.schemeDark[role]), role)
            verify(Qt.colorEqual(CelestinaTheme[role],
                                 CelestinaDesignTokens.schemeDark[role]), role)
        }
    }

    // A colour as its [alpha, red, green, blue] bytes.
    function bytes(value) {
        return [value.a, value.r, value.g, value.b].map(
                    channel => Math.round(channel * 255))
    }

    function test_resolved_roles_keep_their_bytes() {
        // The accent mixed 0.24 towards accentLift, resolved to 8 bits.
        compare(bytes(CelestinaTheme.focusRing), [255, 108, 171, 255])
        // A pressed control drops below its rest (13 %): white at 6 %.
        compare(bytes(CelestinaTheme.controlPressed), [15, 255, 255, 255])
        // Floating (level 3): graphite lifted at 0.80 — 204 — over the blur.
        compare(bytes(CelestinaTheme.glassTint), [204, 28, 30, 37])
        // The card (level 1) is white at 6.7 %.
        compare(bytes(CelestinaTheme.card), [17, 255, 255, 255])
        // One secondary text tone: the floating one is the same bytes.
        compare(bytes(CelestinaTheme.textMuted), [255, 191, 197, 206])
        compare(bytes(CelestinaTheme.textMutedFloating), bytes(CelestinaTheme.textMuted))
        compare(bytes(CelestinaTheme.textFaint), bytes(CelestinaTheme.textMuted))
        // The hairlines are white at 6.5 / 7.5 / 12 / 20 / 18 %.
        compare(bytes(CelestinaTheme.hairlineWindow), [17, 255, 255, 255])
        compare(bytes(CelestinaTheme.hairlineCard), [19, 255, 255, 255])
        compare(bytes(CelestinaTheme.hairlineControl), [31, 255, 255, 255])
        compare(bytes(CelestinaTheme.hairlineControlHover), [51, 255, 255, 255])
        compare(bytes(CelestinaTheme.hairlineControlStrong), [82, 255, 255, 255])
        compare(bytes(CelestinaTheme.hairlineControlStrongHover), [112, 255, 255, 255])
        compare(bytes(CelestinaTheme.dangerHover), [255, 255, 135, 129])
        compare(bytes(CelestinaTheme.dangerPressed), [255, 220, 101, 95])
        compare(CelestinaDesignTokens.motionNoticeDuration, 4000)
        compare(bytes(CelestinaTheme.hairlineFloating), [46, 255, 255, 255])
        // A row under the pointer and under a press: grey, not the accent.
        compare(bytes(CelestinaTheme.contentHover), [17, 255, 255, 255])
        compare(bytes(CelestinaTheme.pressedWash), [26, 255, 255, 255])
        verify(Qt.colorEqual(CelestinaTheme.glassFallback, CelestinaTheme.canvas))
    }

    function test_renamed_scalars_are_the_generated_numbers() {
        compare(CelestinaTheme.radiusLg, CelestinaDesignTokens.radiusLg)
        compare(CelestinaTheme.space2xl, CelestinaDesignTokens.spacingXxl)
        compare(CelestinaTheme.fontBodyBase, CelestinaDesignTokens.typeBody)
        compare(CelestinaTheme.motionFast, CelestinaDesignTokens.motionFast)
        compare(CelestinaTheme.pressRecoilScale, CelestinaDesignTokens.motionPressScale)
        compare(CelestinaTheme.compMenuWidth, CelestinaDesignTokens.controlMenuWidth)
        compare(CelestinaTheme.glassNoiseOpacity, CelestinaDesignTokens.hazeGrain)
        compare(CelestinaTheme.glassNoiseOpacity, 0)
        compare(CelestinaTheme.glassCanvasNoiseOpacity, 0)
        compare(CelestinaTheme.easeOneUi, [0.22, 0.25, 0, 1, 1, 1])
        compare(CelestinaTheme.weightRegular, CelestinaDesignTokens.typeWeightBody)
        compare(CelestinaTheme.weightDemiBold, CelestinaDesignTokens.typeWeightTitle)
    }
}
