#!/usr/bin/env python3
"""Bakes the TV idle screen's edge glow into three seamless MP4 loops.

Run from this directory with FFmpeg on PATH: python3 -B make-idle-glow.py
Each file is a 24-second 640x360 H.264 loop; mpv plays it on repeat, scaled
to the screen. The glow is soft, so a small frame scales up without loss.

The picture: the app's night colour (#100e16) with a band of deep coral,
violet and gold around every edge. A colour wheel turns once per loop. A mask
measures each point's distance from the screen edge (a rounded rectangle, so
the corners match the sides), fades the colour in toward the edge with a
gentle power curve, and lets the fade's reach drift a little along each edge
so no fixed line forms. Every motion completes whole cycles in 24 seconds,
so the last frame meets the first.
"""

import math
import subprocess

LOOP_SECONDS = 24
# Band width in pixels of a 1280-wide screen, by file name.
WIDTHS = {"thin": 48, "medium": 80, "wide": 120}
PEAK = 150  # of 255: TVs brighten the band a lot, so it stays well under full
COLOURS = [(232, 72, 52), (96, 48, 224), (224, 150, 32)]  # coral, violet, gold


def graph(band):
    unit = 8.0  # the mask is 160x90, so one mask pixel is 8 pixels at 1280
    b = band / unit
    w = 2 * math.pi / LOOP_SECONDS
    angle = "atan2(Y-480,X-480)"
    weights = [
        f"pow(0.5+0.5*cos({angle}{offset}),4)" for offset in ("", "-2.094", "+2.094")
    ]
    total = "(" + "+".join(weights) + ")"

    def channel(i):
        mix = "+".join(f"{COLOURS[k][i]}*{weights[k]}" for k in range(3))
        return f"({mix})/{total}"

    qx = f"(abs(X-80)-80+{b})"
    qy = f"(abs(Y-45)-45+{b})"
    edge = f"(-(hypot(max({qx},0),max({qy},0))+min(max({qx},{qy}),0)-{b}))"
    drift = (
        f"({0.14 * b:.3f}*sin(X/18+T*{2 * w:.5f})*cos(Y/12-T*{w:.5f})"
        f"+{0.08 * b:.3f}*sin((X+Y)/15-T*{3 * w:.5f}))"
    )
    fade = f"clip(1-({edge}+{drift})/{b},0,1)"
    return (
        "nullsrc=s=960x960:r=30,trim=end_frame=1,format=gbrp,"
        f"geq=r='{channel(0)}':g='{channel(1)}':b='{channel(2)}',"
        f"loop=loop=-1:size=1,rotate=a=t*{w:.6f}:ow=640:oh=360,format=gbrp[glow];"
        "color=c=0x100e16:s=640x360:r=30,format=gbrp[night];"
        "nullsrc=s=160x90:r=30,format=gray,"
        f"geq=lum='{PEAK}*pow({fade},2.5)',"
        "scale=640:360:flags=bicubic,format=gbrp[edge];"
        "[night][glow][edge]maskedmerge,format=yuv420p[out0]"
    )


for name, band in WIDTHS.items():
    subprocess.run(
        [
            "ffmpeg", "-v", "error", "-y", "-f", "lavfi", "-i", graph(band),
            "-t", str(LOOP_SECONDS), "-c:v", "libx264", "-preset", "slow",
            "-crf", "22", "-pix_fmt", "yuv420p", "-g", "60",
            "-movflags", "+faststart", "-an", f"idle-glow-{name}.mp4",
        ],
        check=True,
    )
