import QtQuick
import org.kde.kwin

Item {
    id: root

    property int desktop: Workspace.currentDesktop.x11DesktopNumber
    property real cx: -1
    property real cy: -1

    function send(method) {
        var args = ["org.holy.Wallpaper", "/org/holy/Wallpaper", "org.holy.Wallpaper", method];
        for (var i = 1; i < arguments.length; i++) {
            args.push(arguments[i]);
        }
        callDBus.apply(null, args);
    }

    function focus(w) {
        if (w) {
            send("Focus", w.resourceClass || "", w.caption || "", !!w.fullScreen);
        }
    }

    function hook(w) {
        w.fullScreenChanged.connect(function () {
            if (Workspace.activeWindow === w) {
                focus(w);
            }
        });
    }

    Connections {
        target: Workspace

        function onWindowActivated(w) {
            root.focus(w);
        }

        function onWindowAdded(w) {
            root.hook(w);
        }

        function onCurrentDesktopChanged() {
            var now = Workspace.currentDesktop.x11DesktopNumber;
            root.send("Desktop", now, root.desktop, Workspace.desktops.length, Workspace.currentDesktop.name);
            root.desktop = now;
        }
    }

    // KWin has no signal for pointer motion, so the position is sampled
    Timer {
        interval: 50
        repeat: true
        running: true
        onTriggered: {
            var p = Workspace.cursorPos;
            if (Math.abs(p.x - root.cx) < 2 && Math.abs(p.y - root.cy) < 2) {
                return;
            }
            root.cx = p.x;
            root.cy = p.y;
            var s = Workspace.virtualScreenSize;
            root.send("Cursor", p.x / s.width, p.y / s.height);
        }
    }

    Component.onCompleted: {
        Workspace.windowList().forEach(hook);
        focus(Workspace.activeWindow);
    }
}
