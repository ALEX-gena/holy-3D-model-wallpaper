import QtQuick
import QtQuick.Effects
import QtQuick.Layouts
import org.kde.plasma.plasmoid
import org.kde.kirigami as Kirigami
import org.kde.taskmanager as TaskManager

PlasmoidItem {
    id: root

    preferredRepresentation: fullRepresentation

    // background apps that should never show up here
    readonly property var resident: ["org.kde.plasmashell", "plasmashell", "holy-wallpaper-settings"]

    TaskManager.TasksModel {
        id: tasks
        groupMode: TaskManager.TasksModel.GroupApplications
        filterByVirtualDesktop: false
        filterByScreen: false
        filterByActivity: false
        filterNotMinimized: false
    }

    fullRepresentation: RowLayout {
        spacing: Kirigami.Units.smallSpacing

        Repeater {
            model: tasks

            MouseArea {
                id: item

                required property var model
                required property int index

                readonly property string appId: String(model.AppId).replace(/\.desktop$/, "")
                readonly property bool resident: root.resident.indexOf(appId) >= 0
                    || String(model.display).indexOf("3D Model Wallpaper") >= 0

                visible: !resident
                Layout.fillHeight: true
                Layout.preferredWidth: visible ? height : 0
                hoverEnabled: true
                onClicked: {
                    var i = tasks.makeModelIndex(index);
                    if (model.IsMinimized || !model.IsActive) {
                        tasks.requestActivate(i);
                    } else {
                        tasks.requestToggleMinimized(i);
                    }
                }

                Kirigami.Icon {
                    anchors.centerIn: parent
                    width: Math.min(parent.width, parent.height) - Kirigami.Units.smallSpacing * 2
                    height: width
                    source: item.model.decoration
                    active: item.containsMouse
                    layer.enabled: true
                    layer.effect: MultiEffect {
                        saturation: -1
                        colorization: 0.12
                        colorizationColor: "#ececee"
                    }
                    opacity: item.model.IsMinimized ? 0.45 : (item.model.IsActive || item.containsMouse ? 1 : 0.75)
                }

                Rectangle {
                    visible: item.model.IsActive
                    anchors.horizontalCenter: parent.horizontalCenter
                    anchors.bottom: parent.bottom
                    width: parent.width * 0.4
                    height: 2
                    radius: 1
                    color: "#ececee"
                }
            }
        }
    }
}
