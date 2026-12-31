# Cómo se ve el instalador. Lo lee dmgbuild, que lo arma sin abrir el Finder.
# El fondo sale de fondo.html. Los nombres quedan sobre una franja donde se leen en claro y oscuro.
app = defines["app"]  # noqa: F821
files = [app]
symlinks = {"Aplicaciones": "/Applications"}
hide_extension = ["Boopcap.app"]
background = "scripts/instalador/fondo.tiff"
window_rect = ((240, 180), (660, 420))
icon_size = 112
text_size = 14
icon_locations = {"Boopcap.app": (170, 212), "Aplicaciones": (490, 212)}
default_view = "icon-view"
show_status_bar = show_tab_view = show_toolbar = show_pathbar = show_sidebar = False
