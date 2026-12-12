import QtQuick
import QtQuick.Layouts
import org.kde.plasma.plasmoid
import org.kde.kirigami as Kirigami
import org.kde.taskmanager as TaskManager

PlasmoidItem {
    id: root

    preferredRepresentation: fullRepresentation

    // background apps that should never show up here
    readonly property var resident: ["org.kde.plasmashell", "plasmashell", "holy-wallpaper-settings"]

    property var shown: null

    TaskManager.TasksModel {
        id: tasks
        groupMode: TaskManager.TasksModel.GroupDisabled
        filterByVirtualDesktop: false
        filterByScreen: false
        filterByActivity: false
        filterNotMinimized: false
    }

    function skip(i) {
        var id = String(tasks.data(i, TaskManager.AbstractTasksModel.AppId)).replace(/\.desktop$/, "");
        var title = String(tasks.data(i, Qt.DisplayRole));
        return resident.indexOf(id) >= 0 || title.indexOf("3D Model Wallpaper") >= 0;
    }

    // minimizing hands focus to another window, so the last active one is kept
    function refresh() {
        var n = tasks.count;
        for (var r = 0; r < n; r++) {
            var i = tasks.index(r, 0);
            if (tasks.data(i, TaskManager.AbstractTasksModel.IsActive) && !skip(i)) {
                shown = tasks.data(i, TaskManager.AbstractTasksModel.WinIdList)[0];
                return;
            }
        }
        if (shown !== null && rowOf(shown) < 0) {
            shown = null;
        }
    }

    function rowOf(id) {
        for (var r = 0; r < tasks.count; r++) {
            var ids = tasks.data(tasks.index(r, 0), TaskManager.AbstractTasksModel.WinIdList);
            if (ids && ids[0] === id) {
                return r;
            }
        }
        return -1;
    }

    Connections {
        target: tasks
        function onDataChanged() { root.refresh() }
        function onRowsInserted() { root.refresh() }
        function onRowsRemoved() { root.refresh() }
        function onModelReset() { root.refresh() }
    }

    Component.onCompleted: refresh()

    fullRepresentation: MouseArea {
        id: area

        readonly property int row: root.shown === null ? -1 : root.rowOf(root.shown)
        readonly property var idx: row < 0 ? null : tasks.index(row, 0)
        readonly property bool hidden: idx !== null && tasks.data(idx, TaskManager.AbstractTasksModel.IsMinimized) === true

        Layout.minimumWidth: height
        Layout.preferredWidth: height
        hoverEnabled: true
        enabled: idx !== null
        onClicked: {
            if (hidden) {
                tasks.requestActivate(idx);
            } else {
                tasks.requestToggleMinimized(idx);
            }
        }

        Kirigami.Icon {
            anchors.centerIn: parent
            width: Math.min(parent.width, parent.height) - Kirigami.Units.smallSpacing * 2
            height: width
            visible: area.idx !== null
            source: area.idx === null ? "" : tasks.data(area.idx, Qt.DecorationRole)
            opacity: area.hidden ? 0.45 : (area.containsMouse ? 0.8 : 1)
            active: area.containsMouse
        }
    }
}
