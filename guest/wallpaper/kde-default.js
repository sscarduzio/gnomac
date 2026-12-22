// Plasma runs this once per machine, when it starts (contents/updates): Gnomac's wallpaper on the desktops for which
// no picture was ever chosen. Plasma saves a picture only when somebody picks one.
for (const d of desktops()) {
    d.currentConfigGroup = ["Wallpaper", "org.kde.image", "General"];
    if (d.wallpaperPlugin == "org.kde.image" && !d.readConfig("Image", "")) {
        d.writeConfig("Image", "file:///usr/share/wallpapers/Gnomac/");
    }
}
