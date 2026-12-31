// A person: their picture cut round, or the first letter of their name.
import QtQuick

Item {
    id: face
    property string picture: ""
    property string name: ""
    property bool chosen: false

    Rectangle {
        anchors.fill: parent
        anchors.margins: -2
        radius: width / 2
        color: face.chosen ? "#5ad6d6" : "#59ffffff"
    }

    Rectangle {
        anchors.fill: parent
        radius: width / 2
        color: "#2c3654"
    }

    Text {
        anchors.centerIn: parent
        visible: !canvas.drawn
        text: face.name.charAt(0).toUpperCase()
        color: "white"
        font.pixelSize: face.width * 0.44
    }

    Canvas {
        id: canvas
        anchors.fill: parent
        property bool drawn: false
        // SDDM gives a grey stand-in where the account has no picture: the letter is nicer
        property string source: face.picture.indexOf("/faces/.face.icon") >= 0 ? "" : face.picture
        onSourceChanged: {
            drawn = false
            if (source !== "")
                loadImage(source)
            requestPaint()
        }
        Component.onCompleted: if (source !== "") loadImage(source)
        onImageLoaded: requestPaint()
        onWidthChanged: requestPaint()
        onPaint: {
            const c = getContext("2d")
            c.reset()
            if (source === "" || !isImageLoaded(source))
                return
            c.beginPath()
            c.arc(width / 2, height / 2, width / 2, 0, Math.PI * 2)
            c.clip()
            c.drawImage(source, 0, 0, width, height)
            drawn = true
        }
    }
}
