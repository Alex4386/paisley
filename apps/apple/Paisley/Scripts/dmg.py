# dmgbuild's settings for Paisley.app's disk image (Scripts/make-dmg.sh): the app beside a link to Applications to
# drag it onto. dmgbuild writes the window's layout itself, so it needs no Finder or AppleScript.
import os.path

app = defines["app"]
files = [app]
symlinks = {"Applications": "/Applications"}
# The volume wears the app's icon (compiled from the asset catalog into AppIcon.icns).
icon = os.path.join(app, "Contents/Resources/AppIcon.icns")
# LZFSE: smaller than zlib, and every macOS Paisley runs on (14+) opens it.
format = "ULFO"
# The size Icon/dmg-background.svg is drawn at; its arrow runs between the two icons below.
window_rect = ((200, 200), (540, 320))
background = defines["background"]
icon_size = 128
icon_locations = {os.path.basename(app): (140, 140), "Applications": (400, 140)}
