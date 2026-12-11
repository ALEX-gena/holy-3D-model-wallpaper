function report(w) {
    if (!w) {
        return;
    }
    callDBus("org.holy.Wallpaper", "/org/holy/Wallpaper", "org.holy.Wallpaper", "Focus",
             w.resourceClass || "", w.caption || "");
}

workspace.windowActivated.connect(report);
report(workspace.activeWindow);
