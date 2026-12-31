"""Draws the human's reference counter for the cases in tv_streak_tests.rs.

    python3 -I docs/streak-counter/make-scenes.py > crates/karaoke-server/src/tv_streak_scenes.txt

Every fifth song tonight is a Campfire and every tenth a Wildfire (the human's pick on
31 December 2026), so the plans are written out here rather than taken from reference.plan().
"""
import importlib.util
from pathlib import Path
spec = importlib.util.spec_from_file_location("reference", Path(__file__).resolve().parent / "reference.py"); R = importlib.util.module_from_spec(spec); spec.loader.exec_module(R)
names = ['person', 'cat', 'fox', 'bear', 'owl']
def plan(kind, number, also, grows, hot):
    total = kind == 'total'
    old = None if total else grows
    entry = ('enter-wildfire' if total or old is None else 'enter-third' if number == 3 else 'enter-wildfire-tick') if hot else 'enter-campfire'
    return dict(number=number, words=R.E['WORDS_TOTAL'] if total else R.E['WORDS_RUN'],
                also=R.E['WORDS_ALSO'].format(run=also) if total and also else '', hot=hot,
                old=old, old_hot=old is not None and old >= 3, entry=entry, loop='wildfire' if hot else 'campfire')
cases = [('run', 2, None, None, False, 'Mei', 1), ('run', 3, None, 2, True, 'Jun', 0), ('run', 4, None, 3, True, 'Alexandria Ocasio-Cortez', 4),
         ('total', 10, None, None, True, 'Mei', 2), ('total', 5, 2, None, False, 'Ana', 3), ('total', 15, 3, None, True, 'Priyanka Ramanathan', 1)]
out = []
for kind, number, also, grows, hot, name, picture in cases:
    p = plan(kind, number, also, grows, hot)
    for t in (0.0, 0.1, 0.36, 0.72, 2.6, 8.3, 30.0):
        ev, flame = R.scene(p, name, names[picture], t)
        out.append(f'case {kind} {number} {also or 0} {grows or 0} {int(hot)} {picture} {t} {name}')
        out.extend(ev)
        out.append('flame ' + ('none' if flame is None else ' '.join(str(v) for v in flame)))
        out.append('')
print('\n'.join(out))
