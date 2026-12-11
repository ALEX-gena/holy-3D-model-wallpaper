function report(w) {
    if (!w) {
        return;
    }
    callDBus("org.holy.Wallpaper", "/org/holy/Wallpaper", "org.holy.Wallpaper", "Focus",
             w.resourceClass || "", w.caption || "", !!w.fullScreen);
}

function hook(w) {
    w.fullScreenChanged.connect(function () {
        if (workspace.activeWindow === w) {
            report(w);
        }
    });
}

workspace.windowList().forEach(hook);
workspace.windowAdded.connect(hook);
workspace.windowActivated.connect(report);
report(workspace.activeWindow);
