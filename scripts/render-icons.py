"""Render checked-in desktop assets from Shell Owl. Run with /usr/bin/python3
on Linux with python3-gi-cairo and gir1.2-rsvg-2.0 after changing the SVG.
"""
from pathlib import Path
import cairo
import gi

gi.require_version("Rsvg", "2.0")
from gi.repository import Rsvg

assets = Path(__file__).resolve().parents[1] / "assets"
mark = (assets / "shell-owl.svg").read_text().replace('#111418', '#ffffff')
tile = mark.replace('<path fill-rule', '''<rect x="1" y="1" width="126" height="126" rx="28" fill="#111418" stroke="#363b43" stroke-width="2"/>
  <g transform="translate(8 8) scale(.875)">
  <path fill-rule''').replace('</svg>', '  </g>\n</svg>')
(assets / "muxroost.svg").write_text(tile)
for state, badge in [
    ("busy", '<circle cx="107" cy="107" r="17" fill="#66e3be" stroke="#111418" stroke-width="6"/>'),
    ("attention", '<path d="M106 82L127 122H85Z" fill="#ffc16d" stroke="#111418" stroke-width="5" stroke-linejoin="round"/><path d="M106 97v12m0 3v5" stroke="#111418" stroke-width="5"/>'),
]:
    (assets / f"muxroost-{state}.svg").write_text(tile.replace('</svg>', f'  {badge}\n</svg>'))


# Match Mini's symbols. Keep the owl visible when the desktop scales the
# notification down and distinguish requests for attention with an amber rim.
symbols = {
    "codex": ("#eff4fa", '<path d="M-10 0l5-8.66H5L10 0 5 8.66H-5Z M-4-3l3 3-3 3M0 3h4"/>'),
    "claude": ("#ff9966", ''.join(
        f'<path transform="rotate({i * 30 + 9})" d="M1.5 0H{9 if i % 2 == 0 else 7}"/>'
        for i in range(12))),
    "opencode": ("#66c6ff", '<rect x="-7.5" y="-7.5" width="15" height="15" rx="2"/>'
                 '<path stroke-width="4" d="M-3.5 2h7"/>'),
    "nax": ("#bf9bff", '<path d="M-7 5l4-10 3 10 4-10 3 10"/>'),
}
for agent, (color, symbol) in symbols.items():
    for suffix, rim in [("", "#363b43"), ("-attention", "#ffc16d")]:
        badge = f"""  <circle cx="96" cy="96" r="29" fill="#111418" stroke="{rim}" stroke-width="4"/>
  <g transform="translate(96 96) scale(2.1)" fill="none" stroke="{color}" stroke-width="1.8" stroke-linejoin="round">
    {symbol}
  </g>"""
        (assets / f"muxroost-agent-{agent}{suffix}.svg").write_text(
            tile.replace('</svg>', f'{badge}\n</svg>'))


def render(svg, size):
    surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, size, size)
    viewport = Rsvg.Rectangle()
    viewport.width = viewport.height = size
    Rsvg.Handle.new_from_data(svg.encode()).render_document(cairo.Context(surface), viewport)
    return surface


render(mark, 128).write_to_png(str(assets / "shell-owl.png"))
render(tile, 256).write_to_png(str(assets / "muxroost.png"))
# Leave a transparent margin around the Dock tile. The macOS package uses
# sips and iconutil to build all standard and Retina sizes from this master.
dock = tile.replace('viewBox="0 0 128 128"', 'viewBox="-15 -15 158 158"')
render(dock, 1024).write_to_png(str(assets / "muxroost-macos.png"))
