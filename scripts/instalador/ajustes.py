# Cómo se ve el instalador. Lo lee dmgbuild, que lo arma sin abrir el Finder.
# El fondo sale de fondo.html. Los nombres quedan sobre un color en el que se leen en claro y oscuro.
app = defines["app"]  # noqa: F821
files = [app]
symlinks = {"Aplicaciones": "/Applications"}
hide_extension = ["Boopcap.app"]
background = "scripts/instalador/fondo.tiff"
window_rect = ((240, 180), (720, 460))
icon_size = 128
text_size = 14
icon_locations = {"Boopcap.app": (134, 266), "Aplicaciones": (522, 196)}
default_view = "icon-view"
show_status_bar = show_tab_view = show_toolbar = show_pathbar = show_sidebar = False
