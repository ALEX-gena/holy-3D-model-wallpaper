import QtQuick
import org.kde.kwin

Item {
    id: root

    property int desktop: 0
    property real cx: -1
    property real cy: -1

    component Call: DBusCall {
        service: "org.holy.Wallpaper"
        path: "/org/holy/Wallpaper"
        dbusInterface: "org.holy.Wallpaper"
    }

    Call { id: focusCall; method: "Focus" }
    Call { id: cursorCall; method: "Cursor" }
    Call { id: desktopCall; method: "Desktop" }

    function send(call, args) {
        call.arguments = args;
        call.call();
    }

    function report(w) {
        if (w) {
            send(focusCall, [w.resourceClass || "", w.caption || "", !!w.fullScreen]);
        }
    }

    function hook(w) {
        w.fullScreenChanged.connect(function () {
            if (Workspace.activeWindow === w) {
                report(w);
            }
        });
    }

    Connections {
        target: Workspace

        function onWindowActivated(w) {
            root.report(w);
        }

        function onWindowAdded(w) {
            root.hook(w);
        }

        function onCurrentDesktopChanged() {
            var now = Workspace.currentDesktop.x11DesktopNumber;
            root.send(desktopCall, [String(now), String(root.desktop), String(Workspace.desktops.length), Workspace.currentDesktop.name]);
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
            root.send(cursorCall, [String(Math.round(p.x * 1000 / s.width)), String(Math.round(p.y * 1000 / s.height))]);
        }
    }

    Component.onCompleted: {
        desktop = Workspace.currentDesktop.x11DesktopNumber;
        Workspace.windows.forEach(hook);
        report(Workspace.activeWindow);
    }
}
