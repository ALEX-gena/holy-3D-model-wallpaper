import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import QtQuick.Dialogs
import org.kde.kirigami as Kirigami
import org.kde.kquickcontrols as KQuickControls

Kirigami.FormLayout {
    id: page

    property alias cfg_Color: colorButton.color
    property alias cfg_Image: imageField.text
    property alias cfg_Command: commandField.text
    property color cfg_ColorDefault
    property string cfg_ImageDefault
    property string cfg_CommandDefault

    KQuickControls.ColorButton {
        id: colorButton
        Kirigami.FormData.label: "Background color:"
        showAlphaChannel: false
    }

    RowLayout {
        Kirigami.FormData.label: "Background image:"
        QQC2.TextField {
            id: imageField
            Layout.fillWidth: true
            placeholderText: "none"
        }
        QQC2.Button {
            text: "Choose..."
            onClicked: chooser.open()
        }
    }

    QQC2.TextField {
        id: commandField
        Kirigami.FormData.label: "Renderer command:"
    }

    FileDialog {
        id: chooser
        nameFilters: ["Images (*.png *.jpg *.jpeg *.webp)"]
        onAccepted: imageField.text = selectedFile
    }
}
