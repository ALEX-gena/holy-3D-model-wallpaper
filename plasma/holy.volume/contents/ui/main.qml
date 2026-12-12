import QtQuick
import QtQuick.Layouts
import org.kde.plasma.plasmoid
import org.kde.plasma.plasma5support as P5Support
import org.kde.kirigami as Kirigami

PlasmoidItem {
    id: root

    preferredRepresentation: fullRepresentation

    property real volume: 0
    property bool muted: false
    property bool open: false
    property bool dragging: false

    readonly property string sink: "@DEFAULT_AUDIO_SINK@"

    P5Support.DataSource {
        id: exec
        engine: "executable"
        connectedSources: []
        onNewData: (source, data) => {
            disconnectSource(source);
            var m = /Volume: ([0-9.]+)( \[MUTED\])?/.exec(data.stdout || "");
            if (m && !root.dragging) {
                root.volume = parseFloat(m[1]);
                root.muted = !!m[2];
            }
        }
    }

    function run(cmd) {
        exec.connectSource(cmd);
    }

    function poll() {
        run("wpctl get-volume " + sink);
    }

    function setVolume(v) {
        volume = Math.max(0, Math.min(1.5, v));
        push.restart();
    }

    // dragging sends a lot of values, only the latest one needs to reach wpctl
    Timer {
        id: push
        interval: 50
        onTriggered: root.run("wpctl set-volume " + root.sink + " " + root.volume.toFixed(2)
            + (root.volume > 0 && root.muted ? " && wpctl set-mute " + root.sink + " 0" : ""))
    }

    Timer {
        interval: 2000
        running: true
        repeat: true
        triggeredOnStart: true
        onTriggered: root.poll()
    }

    Timer {
        id: close
        interval: 1200
        onTriggered: root.open = false
    }

    fullRepresentation: MouseArea {
        id: area

        Layout.fillHeight: true
        Layout.minimumWidth: bar.width
        Layout.preferredWidth: bar.width
        hoverEnabled: true
        acceptedButtons: Qt.NoButton

        onEntered: close.stop()
        onExited: if (!root.dragging) close.restart()
        onWheel: wheel => {
            root.open = true;
            close.restart();
            root.setVolume(root.volume + (wheel.angleDelta.y > 0 ? 0.05 : -0.05));
        }

        Row {
            id: bar
            height: parent.height
            spacing: Kirigami.Units.smallSpacing

            MouseArea {
                width: height
                height: bar.height
                acceptedButtons: Qt.LeftButton | Qt.MiddleButton
                onClicked: mouse => {
                    if (mouse.button === Qt.MiddleButton) {
                        root.muted = !root.muted;
                        root.run("wpctl set-mute " + root.sink + " toggle");
                    } else {
                        root.open = !root.open;
                    }
                }

                Kirigami.Icon {
                    anchors.centerIn: parent
                    width: Math.min(parent.width, parent.height) - Kirigami.Units.smallSpacing * 2
                    height: width
                    isMask: true
                    color: "#ececee"
                    source: root.muted || root.volume === 0 ? "audio-volume-muted"
                        : root.volume < 0.34 ? "audio-volume-low"
                        : root.volume < 0.67 ? "audio-volume-medium" : "audio-volume-high"
                }
            }

            Item {
                id: track
                width: root.open || root.dragging ? Kirigami.Units.gridUnit * 6 : 0
                height: bar.height
                clip: true
                visible: width > 0

                Behavior on width {
                    NumberAnimation { duration: 150; easing.type: Easing.OutCubic }
                }

                Rectangle {
                    id: line
                    anchors.verticalCenter: parent.verticalCenter
                    x: 6
                    width: Kirigami.Units.gridUnit * 6 - 12
                    height: 2
                    radius: 1
                    color: Qt.rgba(1, 1, 1, 0.25)

                    Rectangle {
                        width: parent.width * Math.min(root.volume, 1)
                        height: parent.height
                        radius: 1
                        color: root.muted ? Qt.rgba(0.93, 0.93, 0.94, 0.4) : "#ececee"
                    }

                    Rectangle {
                        x: parent.width * Math.min(root.volume, 1) - width / 2
                        anchors.verticalCenter: parent.verticalCenter
                        width: 8
                        height: 8
                        radius: 4
                        color: "white"
                    }
                }

                MouseArea {
                    id: drag
                    onPressedChanged: root.dragging = pressed
                    anchors.fill: parent
                    onPressed: mouse => set(mouse.x)
                    onPositionChanged: mouse => set(mouse.x)
                    onReleased: close.restart()
                    function set(x) {
                        root.setVolume((x - line.x) / line.width);
                    }
                }
            }
        }
    }
}
