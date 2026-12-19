# dmgbuild settings for Viyal's DMG window. Positions match scripts/make-dmg-background.py.
#
#   dmgbuild -s packaging/dmg/settings.py -D app=path/to/Viyal.app "Viyal" Viyal.dmg
#
# Run it from the repository root; background.tiff comes from scripts/make-dmg-background.py.

import os

app = defines["app"]  # noqa: F821 (dmgbuild provides `defines`)
here = defines.get("dir", "packaging/dmg")  # noqa: F821

format = "UDZO"
filesystem = "HFS+"
files = [app]
symlinks = {"Applications": "/Applications"}
icon_locations = {os.path.basename(app): (170, 172), "Applications": (490, 172)}
hide_extension = [os.path.basename(app)]

background = os.path.join(here, "background.tiff")
# Taller than the art: Finder's path and status bars are global settings and may show anyway.
window_rect = ((200, 120), (660, 428))
default_view = "icon-view"
show_status_bar = False
show_tab_view = False
show_toolbar = False
show_pathbar = False
show_sidebar = False
show_icon_preview = False
icon_size = 112
text_size = 13
arrange_by = None
include_icon_view_settings = True
