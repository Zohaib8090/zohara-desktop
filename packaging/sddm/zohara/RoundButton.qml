// A round pane of frosted glass with a drawn sign: "power", "restart", "sleep", "keyboard" or "go".
import QtQuick

Rectangle {
    id: button
    property string sign: ""
    property string tip: ""
    property real s: 1
    signal pressed()

    width: 48 * s
    height: width
    radius: width / 2
    color: area.pressed ? "#55ffffff" : area.containsMouse || activeFocus ? "#40ffffff" : "#29ffffff"
    border.width: activeFocus ? 2 : 0
    border.color: "#5ad6d6"
    activeFocusOnTab: true
    Accessible.role: Accessible.Button
    Accessible.name: tip
    Keys.onReturnPressed: button.pressed()
    Keys.onEnterPressed: button.pressed()
    Keys.onSpacePressed: button.pressed()

    Canvas {
        anchors.fill: parent
        onWidthChanged: requestPaint()
        onPaint: {
            const c = getContext("2d"), s = button.s, x = width / 2, y = height / 2
            c.reset()
            c.translate(x, y)
            c.scale(s, s)
            c.strokeStyle = "#ffffff"
            c.fillStyle = "#ffffff"
            c.lineWidth = 2.2
            c.lineCap = "round"
            c.lineJoin = "round"
            c.beginPath()
            if (button.sign === "power") {
                c.arc(0, 0, 9.5, -Math.PI / 2 + 0.65, Math.PI * 1.5 - 0.65)
                c.moveTo(0, -11); c.lineTo(0, -1.5)
                c.stroke()
            } else if (button.sign === "restart") {
                c.arc(0, 0, 9, -0.3, Math.PI * 1.65)
                c.stroke()
                c.beginPath()
                c.moveTo(3, -13); c.lineTo(10, -8); c.lineTo(3, -4)
                c.stroke()
            } else if (button.sign === "sleep") {
                c.arc(0, 0, 10, 0.35 * Math.PI, 1.65 * Math.PI, false)
                c.bezierCurveTo(-3, -5, -3, 5, 4.5, 8.9)
                c.fill()
            } else if (button.sign === "keyboard") {
                c.lineWidth = 1.8
                c.strokeRect(-12, -8, 24, 16)
                for (const column of [-7, -2.5, 2.5, 7]) {
                    c.fillRect(column - 1.2, -4.7, 2.4, 2.4)
                    c.fillRect(column - 1.2, -0.7, 2.4, 2.4)
                }
                c.beginPath()
                c.moveTo(-5, 4.5); c.lineTo(5, 4.5)
                c.stroke()
            } else if (button.sign === "go") {
                c.moveTo(-8, 0); c.lineTo(8, 0)
                c.moveTo(2, -6); c.lineTo(8, 0); c.lineTo(2, 6)
                c.stroke()
            }
        }
    }

    MouseArea {
        id: area
        anchors.fill: parent
        hoverEnabled: true
        onClicked: button.pressed()
    }
}
