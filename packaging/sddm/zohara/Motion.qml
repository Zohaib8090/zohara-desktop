// A video wallpaper on the sign-in screen, without sound. Nothing shows when there is none.
import QtQuick
import QtMultimedia

Item {
    property string file: ""
    readonly property bool playing: player.hasVideo && player.error === MediaPlayer.NoError

    onFileChanged: {
        player.stop()
        player.source = file
        if (file !== "")
            player.play()
    }

    MediaPlayer {
        id: player
        loops: MediaPlayer.Infinite
        videoOutput: output
    }
    VideoOutput {
        id: output
        anchors.fill: parent
        visible: parent.playing
        fillMode: VideoOutput.PreserveAspectCrop
    }
}
