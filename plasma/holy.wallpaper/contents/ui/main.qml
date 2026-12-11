import QtQuick
import QtWayland.Compositor
import QtWayland.Compositor.XdgShell
import org.kde.plasma.plasmoid
import org.kde.plasma.plasma5support as P5Support

WallpaperItem {
    id: root

    readonly property string socket: "holy-wallpaper-" + Math.floor(Math.random() * 1e9)
    readonly property real dpr: Screen.devicePixelRatio
    property var toplevel: null
    property string command: ""

    Rectangle {
        anchors.fill: parent
        color: root.configuration.Color
    }

    Image {
        anchors.fill: parent
        source: root.configuration.Image
        visible: status === Image.Ready
        fillMode: Image.PreserveAspectCrop
        asynchronous: true
    }

    // the renderer is an ordinary Wayland client of this nested compositor
    WaylandCompositor {
        id: comp
        socketName: root.socket

        WaylandOutput {
            id: output
            compositor: comp
            window: root.Window.window
            sizeFollowsWindow: false
            scaleFactor: 1
        }

        XdgShell {
            onToplevelCreated: (toplevel, xdgSurface) => {
                root.toplevel = toplevel
                shell.shellSurface = xdgSurface
                root.resize()
            }
        }
    }

    ShellSurfaceItem {
        id: shell
        output: output
        inputEventsEnabled: false
        autoCreatePopupItems: false
        // the client draws in physical pixels, shrink it back to logical size
        transformOrigin: Item.TopLeft
        scale: 1 / root.dpr
        x: 0
        y: 0
    }

    function resize() {
        if (toplevel) {
            toplevel.sendConfigure(Qt.size(Math.round(width * dpr), Math.round(height * dpr)), [XdgToplevel.ActivatedState])
        }
    }

    onWidthChanged: resize()
    onHeightChanged: resize()

    P5Support.DataSource {
        id: runner
        engine: "executable"
        onNewData: (source, data) => {
            disconnectSource(source)
            restart.start()
        }
    }

    Timer {
        id: restart
        interval: 3000
        onTriggered: root.launch()
    }

    function launch() {
        command = "env WAYLAND_DISPLAY=" + socket + " " + configuration.Command + " window"
        runner.connectSource(command)
    }

    Component.onCompleted: launch()
}
