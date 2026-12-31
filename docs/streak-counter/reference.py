"""Reference for the TV build: what to draw at any moment, as ASS events plus one flame frame.
   Port scene() to Rust. Everything adjustable is in counter.env.example; the rest is fixed by the artwork."""
import math, os, re, json
from pathlib import Path
from functools import lru_cache
HERE = Path(__file__).resolve().parent
def _find(name): return next(p for p in (HERE / name, HERE.parent / name) if p.exists())
def load_env():
    env = {}
    for line in _find('counter.env.example').read_text().splitlines():
        m = re.match(r'KARAOKE_STREAK_(\w+)=(.*?)(?:\s+#.*)?$', line)
        if m: env[m[1]] = os.environ.get('KARAOKE_STREAK_' + m[1], m[2])
    return env
E = load_env()
N = lambda k: float(E[k])

# ---- fixed by the artwork (1280x720 overlay units) ----
MARK_H = 225; Z = MARK_H / 646                      # logo units to overlay units; the mark spans x 102.., y -150..496
RING = ((420 - 102) * Z, (230 + 150) * Z)           # ring centre, from the mark's top left
MARK_W = (610 - 102) * Z
GAP = 14                                            # mark to words
FS = (1984 + 494) / 2048                            # Inter: ASS \fs = CSS px * this, because libass sizes by line height
SCALE_ORIGIN_Y = .62                                # the badge shrinks towards (RIGHT_X, 62% down the mark)
PICTURES = json.loads(_find('pictures.json').read_text())   # same drawings as PICTURE_DRAWINGS in tv_notices.rs
WIDTHS = json.loads(_find('widths.json').read_text())        # Inter advance widths, in thousandths of the CSS px size

def text_width(s, font, px): return sum(WIDTHS[font].get(c, 1000 if ord(c) > 0x2e80 else 640) for c in s) / 1000 * px
def bezier(x1, y1, x2, y2):
    def f(x):
        if x <= 0: return 0.
        if x >= 1: return 1.
        lo, hi = 0., 1.
        for _ in range(30):
            t = (lo + hi) / 2
            if 3 * (1 - t) ** 2 * t * x1 + 3 * (1 - t) * t * t * x2 + t ** 3 < x: lo = t
            else: hi = t
        return 3 * (1 - t) ** 2 * t * y1 + 3 * (1 - t) * t * t * y2 + t ** 3
    return f
OUT, SHRINK, IN = bezier(.16, .84, .3, 1), bezier(.5, 0, .2, 1), bezier(.42, 0, 1, 1)
def keys(p, *ks):                                   # (offset, value) stops, straight lines between
    for (a, u), (b, v) in zip(ks, ks[1:]):
        if p <= b: return u + (v - u) * (p - a) / (b - a)
    return ks[-1][1]
def bgr(rgb): return f'&H{rgb[4:6]}{rgb[2:4]}{rgb[0:2]}&'.upper()
def alpha(o): return f'&H{round(255 * (1 - max(0, min(1, o)))):02X}&'
def escape(s): return s.replace('\\', '\\\u2060').replace('{', '\\{').replace('}', '\\}').replace('\n', ' ')

def plan(run=0, total=0):
    """What a song earns, or None. A broken run shows nothing."""
    first, wild, every = int(E['RUN_FROM']), int(E['WILD_FROM']), int(E['TOTAL_EVERY'])
    has_run = run >= first; has_total = every > 0 and total > 0 and total % every == 0
    if E['ENABLED'].lower() != 'true' or not (has_run or has_total): return None
    hot = has_total or run >= wild
    grows = not has_total and run > first
    entry = ('enter-wildfire' if has_total or not grows else 'enter-third' if run == wild else 'enter-wildfire-tick') if hot else 'enter-campfire'
    return dict(number=total if has_total else run, words=E['WORDS_TOTAL'] if has_total else E['WORDS_RUN'],
                also=E['WORDS_ALSO'].format(run=run) if has_total and has_run else '', hot=hot,
                old=run - 1 if grows else None, old_hot=grows and run - 1 >= wild, entry=entry, loop='wildfire' if hot else 'campfire')

def scene(p, name, picture, t, end=None):
    """The counter t seconds after it starts. end: when the song ended, or None.
       Returns (ass events, flame) with flame = (clip, frame number, x, y, scale, opacity); x, y is the mark's top left."""
    right, foot, big = N('RIGHT_X'), N('FOOT_Y'), N('LARGE_SECONDS'); top = foot - MARK_H
    s = SHRINK((t - big) / N('SHRINK_SECONDS')); k = 1 + (N('BADGE_SCALE') - 1) * s
    slide = OUT(t / N('SLIDE_SECONDS')); dx = keys(slide, (0, 170), (.72, -7), (1, 0)); show = keys(slide, (0, 0), (.72, 1), (1, 1))
    if end is not None: show *= 1 - IN((t - end) / N('FADE_OUT_SECONDS'))
    if show <= 0: return [], None
    oy = top + MARK_H * SCALE_ORIGIN_Y
    X, Y = lambda x: right + (x - right) * k + dx, lambda y: oy + (y - oy) * k

    # Layout. The words end at RIGHT_X, the mark sits to their left.
    npx = 28 if len(name) > 11 else 38
    shown = name
    while text_width(shown, 'name', npx) > 270: shown = shown.rstrip('…')[:-1].rstrip() + '…'
    words_w = max(text_width(p['words'], 'words', 34), text_width(p['also'], 'words', 23) if p['also'] else 0, 38 + 9 + text_width(shown, 'name', npx) + 3)
    wx = right - words_w; mx = wx - GAP - MARK_W; cx, cy = mx + RING[0], top + RING[1]
    line = cy - 24; run_y = line + 20.4; also_y = line + 40.8 + 14.4; who_y = line + 40.8 + 3 + (28.75 * (1 - s) if p['also'] else 0) + 23.75

    ev, night = [], bgr(E['COLOR_NIGHT'])
    def shape(x, y, path, colour, o=1., extra='', scale=1.): ev.append(f'{{\\an7\\pos({X(x):.2f},{Y(y):.2f})\\p1\\bord0\\shad0\\fscx{100 * k * scale:.2f}\\fscy{100 * k * scale:.2f}\\1c{colour}\\1a{alpha(o * show)}{extra}}}{path}')
    def text(x, y, an, font, px, s, colour, o=1., border=2., extra='', z=1., italic=1):
        ev.append(f'{{\\an{an}\\pos({X(x):.2f},{Y(y):.2f})\\q2\\fn{font}\\b0\\i{italic}\\fs{px * FS * k * z:.2f}\\bord{border * k * z:.2f}\\shad0\\1c{colour}\\3c{night}\\1a{alpha(o * show)}\\3a{alpha(o * show)}{extra}}}{escape(str(s))}')
    def ellipse(rx, ry):                            # centred drawing: starts at 0,0 so \pos is its top left
        c = .5523; f = lambda *v: ' '.join(f'{a:.1f}' for a in v)
        return (f'm {f(0, ry)} b {f(0, ry - c * ry, rx - c * rx, 0, rx, 0)} b {f(rx + c * rx, 0, 2 * rx, ry - c * ry, 2 * rx, ry)} '
                f'b {f(2 * rx, ry + c * ry, rx + c * rx, 2 * ry, rx, 2 * ry)} b {f(rx - c * rx, 2 * ry, 0, ry + c * ry, 0, ry)}')

    if N('WASH_OPACITY') > 0:                       # 1. dark wash
        l, r, u, d = mx - 135, right + 95, top - 83, foot + 85; rx, ry = (r - l) / 2 * .66, (d - u) / 2 * .66
        shape((l + r) / 2 - rx, (u + d) / 2 - ry, ellipse(rx, ry), night, N('WASH_OPACITY') * .9, f'\\blur{42 * k:.1f}\\clip(0,{N("WASH_TOP_Y"):.0f},1280,720)')
    R = 159 * Z; shape(cx - R, cy - R, ellipse(R, R), night)   # 2. dark mic head, under the ring

    def number(n, hot, z=1., o=1., dy=0.):          # 3. the number
        d = len(str(n)); px = 272 * Z * (1 if d == 1 else .8 if d == 2 else .56); x = cx - 3 * Z
        sp = f'\\fsp{-.05 * px * k * z:.2f}' if d > 1 else ''
        if hot:
            glow = bgr(E['COLOR_HOT_GLOW'])
            text(x, cy + dy, 5, E['FONT_NUMBER'], px, n, glow, o * .55, 5, f'{sp}\\3c{glow}\\3a{alpha(o * show * .55)}\\blur{9 * k:.1f}', z)
            text(x, cy + dy, 5, E['FONT_NUMBER'], px, n, glow, o, 1.5, f'{sp}\\3c{glow}\\blur{3 * k:.1f}', z)
            text(x, cy + dy, 5, E['FONT_NUMBER'], px, n, bgr(E['COLOR_HOT']), o, 0, sp, z)
        else:
            sh = bgr(E['COLOR_NUMBER_SHADOW'])
            text(x + .045 * px, cy + dy + .055 * px, 5, E['FONT_NUMBER'], px, n, sh, o, 0, sp, z)
            text(x, cy + dy, 5, E['FONT_NUMBER'], px, n, bgr(E['COLOR_NUMBER']), o, 1.5, sp, z)
    at = N('TICK_SECONDS') if p['old'] is not None else N('LAND_SECONDS')
    if p['old'] is not None and t < at + .13:
        q = IN((t - at) / .13); number(p['old'], p['old_hot'], 1 - .25 * q, 1 - q, -.45 * 272 * Z * q)
    if t >= at:
        q = OUT((t - at) / .38); number(p['number'], p['hot'], keys(q, (0, 1.7), (.55, .9), (.78, 1.05), (1, 1)), keys(q, (0, 0), (.55, 1), (1, 1)))

    white = bgr(E['COLOR_TEXT'])                    # 4. words, picture and name
    text(wx, run_y, 4, E['FONT_WORDS'], 34, p['words'], white)
    if p['also'] and t < big: text(wx, also_y, 4, E['FONT_WORDS'], 23, p['also'], bgr(E['COLOR_NUMBER']))
    shape(wx, who_y - 19, ellipse(19, 19), bgr(E['COLOR_NUMBER']))
    q = 38 / 212                                    # the picture's outline, on the same 144-unit grid as tv_notices.rs
    ev.append(f'{{\\an7\\pos({X(wx + 34 * q):.2f},{Y(who_y - 19 + 34 * q):.2f})\\p1\\bord{1.17 * k:.2f}\\shad0\\fscx{100 * k * q:.2f}\\fscy{100 * k * q:.2f}\\1a&HFF&\\3c{night}\\3a{alpha(show)}}}{PICTURES.get(picture, PICTURES["person"])}')
    text(wx + 47, who_y, 4, E['FONT_NAME'], npx, shown, white, italic=0)

    left = 1 - t / big                              # 5. the draining bar
    fade = 1 if t < big else max(0, 1 - (t - big) / .2)
    if fade > 0:
        w, y = right - mx, foot + 12
        shape(mx, y, f'm 0 0 l {w:.1f} 0 l {w:.1f} 5 l 0 5', white, .18 * fade)
        a, b = ([int(E[c][i:i + 2], 16) for i in (0, 2, 4)] for c in ('COLOR_BAR_FROM', 'COLOR_BAR_TO')); n = 24
        for i in range(n):
            if left > 0:
                c = ''.join(f'{round(u + (v - u) * i / (n - 1)):02x}' for u, v in zip(a, b)); g = w * left / n
                shape(mx + g * i, y, f'm 0 0 l {g + .3:.2f} 0 l {g + .3:.2f} 5 l 0 5', bgr(c), fade)

    f, n = int(t * 25 + 1e-6), 65                   # 6. the flame: entry clip, then its loop
    flame = (p['entry'], f) if f < n else (p['loop'], (f - n) % {'campfire': 183, 'wildfire': 142}[p['loop']])
    return ev, (*flame, X(mx), Y(top), k, show)
