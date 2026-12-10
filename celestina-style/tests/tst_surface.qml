import QtQuick
import QtQuick.Window
import QtTest
import CelestinaStyle

// The semantic surfaces sit on the levels of DESIGN §5.2: the canvas is level 0
// and wears no hairline, a card-like role is level 1, an elevated one is level 2
// (the control plate), and a selected one is the accent wash with no hairline.
// A row highlight paints grey under the pointer and under a press, and the
// accent only for selection.
TestCase {
    id: testCase

    name: "CelestinaSurface"
    when: testWindow.visible

    Window {
        id: testWindow

        width: 320
        height: 160
        visible: true

        CelestinaSurface { id: canvas; role: CelestinaSurface.Canvas; width: 40; height: 40 }
        CelestinaSurface { id: panel; role: CelestinaSurface.Panel; width: 40; height: 40 }
        CelestinaSurface { id: tonal; role: CelestinaSurface.Tonal; width: 40; height: 40 }
        CelestinaSurface { id: elevated; role: CelestinaSurface.Elevated; width: 40; height: 40 }
        CelestinaSurface { id: selected; role: CelestinaSurface.Selected; width: 40; height: 40 }
        CelestinaSurface { id: overPage; role: CelestinaSurface.Elevated; overContent: true; width: 40; height: 40 }
        CelestinaRowHighlight { id: content; family: CelestinaRowHighlight.Content; width: 40; height: 40 }
    }

    function test_the_canvas_wears_no_hairline() {
        verify(Qt.colorEqual(canvas.fill, CelestinaTheme.canvas))
        compare(canvas.background.border.width, 0)
    }

    function test_card_roles_are_level_one() {
        for (const surface of [panel, tonal]) {
            verify(Qt.colorEqual(surface.fill, CelestinaTheme.card))
            verify(Qt.colorEqual(surface.background.border.color, CelestinaTheme.hairlineCard))
            compare(surface.background.border.width, CelestinaTheme.borderHairline)
        }
    }

    function test_elevated_is_level_two() {
        verify(Qt.colorEqual(elevated.fill, CelestinaTheme.controlFill))
        verify(Qt.colorEqual(elevated.background.border.color, CelestinaTheme.hairlineControl))
        compare(elevated.background.border.width, CelestinaTheme.borderHairline)
    }

    // Over a page or a photograph the plate is opaque: the canvas lies under
    // its fill. On a window it has no backing.
    function test_a_surface_over_content_is_opaque() {
        const backing = findChild(overPage.background, "celestina-surface-backing")
        verify(backing && backing.visible)
        verify(backing.z < 0)
        compare(backing.color.a, 1)
        verify(Qt.colorEqual(backing.color, CelestinaTheme.canvas))
        verify(Qt.colorEqual(overPage.background.color, CelestinaTheme.controlFill))
        verify(Qt.colorEqual(overPage.background.border.color, CelestinaTheme.hairlineControl))
        verify(!findChild(elevated.background, "celestina-surface-backing").visible)
    }

    function test_selected_is_the_accent_wash_without_a_hairline() {
        verify(Qt.colorEqual(selected.fill, CelestinaTheme.surfaceSelected))
        compare(selected.background.border.width, 0)
    }

    function test_a_content_row_is_grey_until_it_is_selected() {
        content.hovered = true
        tryVerify(function() { return Qt.colorEqual(content.color, CelestinaTheme.contentHover) })
        content.pressed = true
        tryVerify(function() { return Qt.colorEqual(content.color, CelestinaTheme.pressedWash) })
        content.pressed = false
        content.hovered = false
        content.selected = true
        tryVerify(function() { return Qt.colorEqual(content.color, CelestinaTheme.badgeAccentFill) })
        content.selected = false
    }
}
