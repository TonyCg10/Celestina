import QtQuick

// Canonical L0 window backdrop: the window is transparent and the compositor
// blurs what lies behind it, so this paints the window tint (graphite at 0.90,
// `compositorGlassTint`) over that blur. The floating tint (`glassTint`) is the
// level above and is never a window's. The grain below paints at the token's
// alpha, which is 0. Apps may place restrained decorative children inside it,
// but the material stays suite-owned.
Rectangle {
    color: CelestinaTheme.compositorGlassTint

    Image {
        anchors.fill: parent
        source: Qt.resolvedUrl(".").toString().startsWith("file:")
                ? Qt.resolvedUrl("icons/haze-noise.png")
                : "qrc:/qt/qml/CelestinaStyle/icons/haze-noise.png"
        fillMode: Image.Tile
        opacity: CelestinaTheme.glassCanvasNoiseOpacity
        smooth: false
    }
}
