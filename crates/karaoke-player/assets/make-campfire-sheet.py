#!/usr/bin/env python3
"""Packs the Campfire flame into the sprite sheet that make-idle-glow.py bakes in.

Run from this directory with Pillow installed:
    python3 -B make-campfire-sheet.py path/to/karustoke-flame-campfire.webp

The source is the human's Open flame Campfire animation: 183 frames of 480 px
at 25 frames a second, a 7.32-second loop. Each frame is scaled to a 76 px cell,
which makes the logo's mark 44 px tall on a 1280x720 screen, and the cells are
laid out 14 to a row in frame order.
"""

import sys

from PIL import Image

CELL = 76
COLUMNS = 14

source = Image.open(sys.argv[1])
frames = source.n_frames
rows = -(-frames // COLUMNS)
sheet = Image.new("RGBA", (CELL * COLUMNS, CELL * rows), (0, 0, 0, 0))
for index in range(frames):
    source.seek(index)
    frame = source.convert("RGBA").resize((CELL, CELL), Image.Resampling.LANCZOS)
    sheet.paste(frame, ((index % COLUMNS) * CELL, (index // COLUMNS) * CELL))
sheet.save("campfire-sheet.png", optimize=True)
print(f"{frames} frames")
