import QtQuick
import QtQuick.Layouts
import org.kde.plasma.plasmoid
import org.kde.plasma.plasma5support as P5Support
import org.kde.plasma.private.mpris as Mpris
import org.kde.kirigami as Kirigami

PlasmoidItem {
    id: root

    preferredRepresentation: fullRepresentation

    property var player: null
    readonly property bool playing: !!player && player.playbackStatus === Mpris.PlaybackStatus.Playing
    readonly property bool loaded: !!player && player.track !== ""

    toolTipMainText: loaded ? player.track : "Spotify"
    toolTipSubText: loaded ? [player.artist, player.album].filter(s => s).join("\n")
        : player ? "" : "クリックで起動"

    Mpris.Mpris2Model {
        id: mpris
    }

    // the model also lists browsers and other players
    Instantiator {
        model: mpris
        delegate: QtObject {
            required property var model
            readonly property var container: model.container
            readonly property bool spotify: !model.isMultiplexer && !!container && container.desktopEntry === "spotify"

            onSpotifyChanged: if (spotify) root.player = container
            Component.onCompleted: if (spotify) root.player = container
            Component.onDestruction: if (root && root.player === container) root.player = null
        }
    }

    P5Support.DataSource {
        id: exec
        engine: "executable"
        connectedSources: []
        onNewData: source => disconnectSource(source)
    }

    function open() {
        if (player)
            player.Raise();
        else
            exec.connectSource("kioclient exec /usr/share/applications/spotify.desktop");
    }

    fullRepresentation: MouseArea {
        id: area

        Layout.fillHeight: true
        Layout.minimumWidth: bar.width
        Layout.preferredWidth: bar.width
        hoverEnabled: true
        acceptedButtons: Qt.LeftButton | Qt.MiddleButton
        onClicked: mouse => {
            if (mouse.button === Qt.LeftButton)
                root.open();
            else if (root.player)
                root.player.PlayPause();
        }

        Row {
            id: bar
            height: parent.height
            spacing: Kirigami.Units.smallSpacing

            Item {
                width: height
                height: bar.height

                Image {
                    id: cover
                    anchors.centerIn: parent
                    width: parent.height - Kirigami.Units.smallSpacing * 2
                    height: width
                    sourceSize: Qt.size(width * 2, height * 2)
                    source: root.loaded ? root.player.artUrl : ""
                    fillMode: Image.PreserveAspectCrop
                    asynchronous: true
                }

                Kirigami.Icon {
                    anchors.fill: cover
                    visible: cover.status !== Image.Ready
                    source: "emblem-music-symbolic"
                    isMask: true
                    color: "#ececee"
                    opacity: root.player ? 1 : 0.35
                }
            }

            Text {
                anchors.verticalCenter: parent.verticalCenter
                visible: root.loaded
                width: Math.min(implicitWidth, Kirigami.Units.gridUnit * 12)
                elide: Text.ElideRight
                textFormat: Text.PlainText
                text: !root.loaded ? "" : root.player.artist ? root.player.track + " - " + root.player.artist : root.player.track
                color: "#ececee"
                opacity: root.playing ? 1 : 0.55
                font: Kirigami.Theme.smallFont
            }

            Row {
                id: buttons
                height: bar.height
                width: root.loaded && area.containsMouse ? implicitWidth : 0
                clip: true
                visible: width > 0

                Behavior on width {
                    NumberAnimation { duration: 150; easing.type: Easing.OutCubic }
                }

                Repeater {
                    model: [
                        { icon: "media-skip-backward-symbolic", call: "Previous", can: "canGoPrevious" },
                        { icon: root.playing ? "media-playback-pause-symbolic" : "media-playback-start-symbolic", call: "PlayPause", can: "canControl" },
                        { icon: "media-skip-forward-symbolic", call: "Next", can: "canGoNext" }
                    ]

                    MouseArea {
                        required property var modelData
                        width: Kirigami.Units.iconSizes.smallMedium
                        height: buttons.height
                        enabled: !!root.player && root.player[modelData.can]
                        onClicked: root.player[modelData.call]()

                        Kirigami.Icon {
                            anchors.centerIn: parent
                            width: Kirigami.Units.iconSizes.small
                            height: width
                            source: parent.modelData.icon
                            isMask: true
                            color: "#ececee"
                            opacity: parent.enabled ? 1 : 0.35
                        }
                    }
                }
            }
        }
    }
}
