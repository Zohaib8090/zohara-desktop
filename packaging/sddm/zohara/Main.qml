// Zohara's sign-in screen (SDDM), made to look like Zohara's lock screen: clock, person, password, round buttons.
import QtQuick

Rectangle {
    id: root
    width: 1280
    height: 800
    color: "#080a10"

    readonly property real s: Math.max(0.5, Math.min(height / 800, width / 1280))
    property int who: Math.max(0, userModel.lastIndex)
    property int session: Math.max(0, sessionModel.lastIndex)
    property string said: ""
    property bool checking: false
    // "shutdown" or "restart" while the question is on the screen
    property string asking: ""
    property bool keyboardShown: false

    // the chosen person and session, read from SDDM's lists
    property string userName: ""
    property string shownName: ""
    property string userPicture: ""
    property string sessionName: ""

    Repeater {
        model: userModel
        delegate: Item {
            required property int index
            required property var model
            readonly property bool mine: index === root.who
            function take() {
                if (!mine)
                    return
                root.userName = model.name
                root.shownName = model.realName || model.name
                root.userPicture = String(model.icon)
            }
            onMineChanged: take()
            Component.onCompleted: take()
        }
    }

    Repeater {
        model: sessionModel
        delegate: Item {
            required property int index
            required property var model
            readonly property bool mine: index === root.session
            function take() {
                if (mine)
                    root.sessionName = model.name
            }
            onMineChanged: take()
            Component.onCompleted: take()
        }
    }

    function signIn() {
        if (checking)
            return
        checking = true
        said = ""
        sddm.login(userName, password.text, session)
    }

    Connections {
        target: sddm
        function onLoginFailed() {
            root.checking = false
            root.said = "That password is not right"
            password.text = ""
            password.forceActiveFocus()
            shake.restart()
        }
    }

    // the background: Zohara's plain one, or the chosen picture, darkened as on the lock screen
    Rectangle {
        anchors.fill: parent
        gradient: Gradient {
            GradientStop { position: 0; color: "#1a223a" }
            GradientStop { position: 1; color: "#080a10" }
        }
    }
    Rectangle {
        anchors.fill: parent
        visible: config.type === "color" && String(config.color) !== ""
        color: visible ? config.color : "transparent"
    }
    Image {
        id: wallpaper
        anchors.fill: parent
        // the chosen person's own, left there by the desktop they used last (zohara-greeter); else the theme's
        readonly property string theirs: root.userName ? "file:///var/lib/zohara-greeter/" + encodeURIComponent(root.userName) + "/wallpaper" : ""
        readonly property string usual: config.type === "image" && config.background ? config.background : ""
        property string without: ""
        source: theirs && theirs !== without ? theirs : usual
        onStatusChanged: if (status === Image.Error && String(source) === theirs) without = theirs
        fillMode: Image.PreserveAspectCrop
        asynchronous: true
        cache: false
    }
    // the moving wallpaper, over the picture. In a file of its own: without Qt Multimedia only this part is missing
    Loader {
        id: motion
        anchors.fill: parent
        source: "Motion.qml"
        onLoaded: item.file = Qt.binding(function () { return root.userName ? "file:///var/lib/zohara-greeter/" + encodeURIComponent(root.userName) + "/video" : "" })
    }
    Rectangle {
        anchors.fill: parent
        visible: wallpaper.status === Image.Ready || (motion.item !== null && motion.item.playing)
        color: "#8c000000"
    }
    MouseArea {
        anchors.fill: parent
        onClicked: password.forceActiveFocus()
    }

    Column {
        id: block
        anchors.horizontalCenter: parent.horizontalCenter
        y: Math.max(8, (root.height - (root.keyboardShown ? panel.height : 0) - height) / 2 - (root.keyboardShown ? 0 : 20 * root.s))
        spacing: 10 * root.s

        Text {
            id: clock
            anchors.horizontalCenter: parent.horizontalCenter
            color: "white"
            font.pixelSize: (root.keyboardShown ? 72 : 132) * root.s
            function tick() { text = Qt.formatTime(new Date(), "hh:mm") }
            Component.onCompleted: tick()
            Timer { interval: 1000; running: true; repeat: true; onTriggered: { clock.tick(); day.tick() } }
        }
        Text {
            id: day
            anchors.horizontalCenter: parent.horizontalCenter
            color: "#b2bcd0"
            font.pixelSize: 24 * root.s
            function tick() { text = new Date().toLocaleDateString(Qt.locale("en_GB"), "dddd, d MMMM") }
            Component.onCompleted: tick()
        }
        Item { width: 1; height: 18 * root.s }
        Face {
            anchors.horizontalCenter: parent.horizontalCenter
            width: 96 * root.s
            height: width
            picture: root.userPicture
            name: root.shownName
        }
        Text {
            anchors.horizontalCenter: parent.horizontalCenter
            text: root.shownName
            color: "white"
            font.pixelSize: 24 * root.s
        }
        Item {
            id: field
            anchors.horizontalCenter: parent.horizontalCenter
            width: 340 * root.s
            height: 52 * root.s
            property real shift: 0
            SequentialAnimation {
                id: shake
                NumberAnimation { target: field; property: "shift"; to: 14; duration: 60 }
                NumberAnimation { target: field; property: "shift"; to: -12; duration: 90 }
                NumberAnimation { target: field; property: "shift"; to: 8; duration: 90 }
                NumberAnimation { target: field; property: "shift"; to: 0; duration: 70 }
            }
            Rectangle {
                x: field.shift
                width: parent.width
                height: parent.height
                radius: height / 2
                color: "#d1121624"
                border.width: 1.5
                border.color: root.said !== "" ? "#ff968c" : root.checking ? "#5ad6d6" : "#59ffffff"

                TextInput {
                    id: password
                    anchors.fill: parent
                    anchors.leftMargin: 24 * root.s
                    anchors.rightMargin: 56 * root.s
                    verticalAlignment: TextInput.AlignVCenter
                    color: "white"
                    font.pixelSize: 20 * root.s
                    echoMode: TextInput.Password
                    inputMethodHints: Qt.ImhSensitiveData | Qt.ImhNoPredictiveText | Qt.ImhNoAutoUppercase
                    clip: true
                    focus: true
                    onTextEdited: root.said = ""
                    onAccepted: root.signIn()
                    Text {
                        anchors.verticalCenter: parent.verticalCenter
                        visible: password.text === ""
                        text: root.checking ? "Signing in…" : "Password"
                        color: "#b2bcd0"
                        font.pixelSize: 18 * root.s
                    }
                }
                RoundButton {
                    anchors.right: parent.right
                    anchors.rightMargin: 4 * root.s
                    anchors.verticalCenter: parent.verticalCenter
                    s: root.s
                    width: 44 * root.s
                    sign: "go"
                    tip: "Sign in"
                    onPressed: root.signIn()
                }
            }
        }
        Text {
            anchors.horizontalCenter: parent.horizontalCenter
            height: 24 * root.s
            text: root.said !== "" ? root.said : keyboard.capsLock ? "Caps Lock is on" : ""
            color: root.said !== "" ? "#ff968c" : "#5ad6d6"
            font.pixelSize: 17 * root.s
        }
        // the other people of this computer
        Row {
            anchors.horizontalCenter: parent.horizontalCenter
            spacing: 14 * root.s
            visible: userModel.count > 1 && !root.keyboardShown
            Repeater {
                model: userModel
                delegate: Column {
                    id: person
                    required property int index
                    required property var model
                    spacing: 6 * root.s
                    activeFocusOnTab: true
                    function choose() {
                        root.who = index
                        root.said = ""
                        password.text = ""
                        password.forceActiveFocus()
                    }
                    Keys.onReturnPressed: choose()
                    Keys.onSpacePressed: choose()
                    Face {
                        anchors.horizontalCenter: parent.horizontalCenter
                        width: 48 * root.s
                        height: width
                        picture: String(person.model.icon)
                        name: person.model.realName || person.model.name
                        chosen: person.index === root.who || person.activeFocus
                        MouseArea { anchors.fill: parent; onClicked: person.choose() }
                    }
                    Text {
                        anchors.horizontalCenter: parent.horizontalCenter
                        text: person.model.realName || person.model.name
                        color: person.index === root.who ? "white" : "#b2bcd0"
                        font.pixelSize: 14 * root.s
                    }
                }
            }
        }
    }

    // bottom left: the on-screen keyboard, the session, the keyboard layout
    Row {
        anchors.left: parent.left
        anchors.bottom: parent.bottom
        anchors.margins: 16 * root.s
        spacing: 12 * root.s
        visible: !root.keyboardShown
        RoundButton {
            s: root.s
            sign: "keyboard"
            tip: "On-screen keyboard"
            visible: panel.status === Loader.Ready
            onPressed: { root.keyboardShown = true; password.forceActiveFocus(); Qt.inputMethod.show() }
        }
        Pill {
            s: root.s
            label: root.sessionName
            visible: sessionModel.rowCount() > 1
            onPressed: root.session = (root.session + 1) % sessionModel.rowCount()
        }
        Pill {
            s: root.s
            visible: keyboard.layouts.length > 1
            label: keyboard.layouts.length > 1 ? keyboard.layouts[keyboard.currentLayout].longName : ""
            onPressed: keyboard.currentLayout = (keyboard.currentLayout + 1) % keyboard.layouts.length
        }
    }

    // bottom right: sleep, restart, shut down
    Row {
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        anchors.margins: 16 * root.s
        spacing: 12 * root.s
        visible: !root.keyboardShown
        RoundButton { s: root.s; sign: "sleep"; tip: "Sleep"; visible: sddm.canSuspend; onPressed: sddm.suspend() }
        RoundButton { s: root.s; sign: "restart"; tip: "Restart"; visible: sddm.canReboot; onPressed: root.asking = "restart" }
        RoundButton { s: root.s; sign: "power"; tip: "Shut down"; visible: sddm.canPowerOff; onPressed: root.asking = "shutdown" }
    }

    Loader {
        id: panel
        source: "VirtualKeyboard.qml"
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        visible: root.keyboardShown
    }
    Pill {
        anchors.right: parent.right
        anchors.bottom: panel.top
        anchors.margins: 12 * root.s
        s: root.s
        label: "Hide keyboard"
        visible: root.keyboardShown
        onPressed: { root.keyboardShown = false; Qt.inputMethod.hide() }
    }
    // the question before the computer goes off
    Rectangle {
        anchors.fill: parent
        visible: root.asking !== ""
        color: "#99000000"
        onVisibleChanged: if (visible) cancel.forceActiveFocus(); else password.forceActiveFocus()
        MouseArea { anchors.fill: parent }
        Keys.onEscapePressed: root.asking = ""
        Rectangle {
            anchors.centerIn: parent
            width: 380 * root.s
            height: 160 * root.s
            radius: 18 * root.s
            color: "#161c30"
            border.color: "#40ffffff"
            Text {
                anchors.horizontalCenter: parent.horizontalCenter
                y: 30 * root.s
                text: root.asking === "restart" ? "Restart?" : "Shut down?"
                color: "white"
                font.pixelSize: 24 * root.s
                font.bold: true
            }
            Row {
                anchors.horizontalCenter: parent.horizontalCenter
                anchors.bottom: parent.bottom
                anchors.bottomMargin: 24 * root.s
                spacing: 16 * root.s
                Pill { id: cancel; s: root.s; width: 150 * root.s; label: "Cancel"; onPressed: root.asking = "" }
                Pill {
                    s: root.s
                    width: 150 * root.s
                    label: root.asking === "restart" ? "Restart" : "Shut down"
                    strong: true
                    onPressed: root.asking === "restart" ? sddm.reboot() : sddm.powerOff()
                }
            }
        }
    }

    Component.onCompleted: password.forceActiveFocus()
}
