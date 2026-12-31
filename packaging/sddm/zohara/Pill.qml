// A rounded button with words.
import QtQuick

Rectangle {
    id: pill
    property string label: ""
    property real s: 1
    property bool strong: false
    signal pressed()

    width: words.implicitWidth + 40 * s
    height: 48 * s
    radius: height / 2
    color: strong ? (area.containsMouse ? "#3fbcbc" : "#2fa5a5") : area.containsMouse || activeFocus ? "#40ffffff" : "#29ffffff"
    border.width: activeFocus ? 2 : 0
    border.color: "#5ad6d6"
    activeFocusOnTab: true
    Accessible.role: Accessible.Button
    Accessible.name: label
    Keys.onReturnPressed: pill.pressed()
    Keys.onEnterPressed: pill.pressed()
    Keys.onSpacePressed: pill.pressed()

    Text {
        id: words
        anchors.centerIn: parent
        text: pill.label
        color: "white"
        font.pixelSize: 16 * pill.s
    }

    MouseArea {
        id: area
        anchors.fill: parent
        hoverEnabled: true
        onClicked: pill.pressed()
    }
}
