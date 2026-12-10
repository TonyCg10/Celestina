import QtQuick
import QtQuick.Controls

// Semantic container for every non-floating Celestina surface.
//
// Consumers choose the surface's meaning and geometry; the design system owns
// its fill, foreground pairing and shape. Floating and modal layers continue to
// use GlassSurface/GlassCard because they also need a backdrop source.
//
// Levels (DESIGN §5.2): the window canvas is level 0 and wears no hairline of
// its own; Panel, Grouped, Content and Tonal are level 1 (a card: white at
// 6.7 %, hairline at 7.5 %); Elevated is level 2 (the control plate: white at
// 13 %, hairline at 12 %). Selected is the accent wash, not a level, and
// wears no hairline: state is a move between levels, not a new outline.
Pane {
    id: control

    enum Role {
        Canvas,
        Panel,
        Grouped,
        Content,
        Tonal,
        Elevated,
        Selected
    }

    property int role: CelestinaSurface.Grouped

    readonly property color ink: role === CelestinaSurface.Canvas
                                         ? CelestinaTheme.canvasInk
                                      : role === CelestinaSurface.Elevated
                                         ? CelestinaTheme.elevatedInk
                                         : CelestinaTheme.cardInk

    // A caller may set its own corner when the surface has to agree with
    // something outside the design system — the window's own rounding, for
    // instance. Below zero means "use the role's".
    property int radiusOverride: -1

    readonly property real radius: control.radiusOverride >= 0
                                          ? control.radiusOverride
                                       : role === CelestinaSurface.Canvas
                                          ? 0
                                        : role === CelestinaSurface.Content
                                          || role === CelestinaSurface.Tonal
                                          || role === CelestinaSurface.Selected
                                          ? CelestinaTheme.radiusMd
                                          : CelestinaTheme.radiusLg

    readonly property color fill: role === CelestinaSurface.Canvas
                                         ? CelestinaTheme.canvas
                                      : role === CelestinaSurface.Elevated
                                         ? CelestinaTheme.controlFill
                                      : role === CelestinaSurface.Selected
                                         ? CelestinaTheme.surfaceSelected
                                         : CelestinaTheme.card

    // The 1 px inner stroke of the role's level; clear where there is none.
    readonly property color hairline: role === CelestinaSurface.Canvas
                                             || role === CelestinaSurface.Selected
                                             ? CelestinaTheme.clear
                                          : role === CelestinaSurface.Elevated
                                             ? CelestinaTheme.hairlineControl
                                             : CelestinaTheme.hairlineCard

    // A surface that lies over something that is not the window (a document's
    // page, a photograph) cannot be translucent: it paints the canvas colour
    // under its fill, so the level shows the tone it has on a window.
    property bool overContent: false

    padding: 0

    background: Rectangle {
        radius: control.radius
        color: control.fill
        border.width: control.hairline.a > 0 ? CelestinaTheme.borderHairline : 0
        border.color: control.hairline

        // Behind the fill (a negative z paints under the parent's own colour).
        Rectangle {
            objectName: "celestina-surface-backing"
            z: -1
            anchors.fill: parent
            radius: parent.radius
            visible: control.overContent
            color: CelestinaTheme.canvas
        }
    }
}
