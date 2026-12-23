#!/usr/bin/env python3
"""Redraws the README's screenshots from the real TUI.

  docs/images/shoot.py [shot...]

Has this checkout's build draw the made-up tickets in fixtures/, then turns
what it shows into pictures with Chrome. Needs Chrome (or $CHROME) and the
JetBrains Mono font. Nothing is read from Linear or your own state.
"""

import json
import os
import re
import subprocess
import sys
import tempfile
import unicodedata
from concurrent.futures import ThreadPoolExecutor
from datetime import datetime, timedelta, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "docs/images"
CHROME = os.environ.get("CHROME", "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
COLS = 150

BACKGROUND, FOREGROUND, TITLE_BAR = "#1E2528", "#F8F9E8", "#191E21"
ANSI = [
    "#45475A", "#F38BA8", "#A6E3A1", "#F9E2AF", "#89B4FA", "#F5C2E7", "#94E2D5", "#BAC2DE",
    "#585B70", "#F38BA8", "#A6E3A1", "#F9E2AF", "#89B4FA", "#F5C2E7", "#94E2D5", "#A6ADC8",
]

# How tall each shot is and the keys it presses, as `render --keys` takes them.
SHOTS = {
    "list": (32, "j space j space gg"),
    "conversation": (26, "m"),
    "sub-issue": (26, "jj enter m gg j enter"),
    "status": (26, "e s jjj"),
    "open": (26, "go"),
    "setup": (28, "T"),
}

# How many hours ago things happened, newest first, so ages read naturally.
HOURS = [0.2, 1, 3, 7, 20, 27, 49, 75, 98, 120, 146, 170]


def recent(fixture):
    """The fixture with its dates moved to the last few days."""
    now = datetime.now(timezone.utc)
    ages = {}

    def stamp(hours):
        return (now - timedelta(hours=hours)).strftime("%Y-%m-%dT%H:%M:%S.000Z")

    def moved(value, hours):
        if isinstance(value, list):
            return [moved(item, hours + at) for at, item in enumerate(value)]
        if not isinstance(value, dict):
            return value
        if "identifier" in value:
            hours = ages.setdefault(value["identifier"], HOURS[len(ages) % len(HOURS)])
        return {
            key: stamp(hours) if key.endswith("_at") and isinstance(inner, str) else moved(inner, hours)
            for key, inner in value.items()
        }

    return {key: moved(value, 0.2) for key, value in fixture.items()}


def xterm(index):
    if index < 16:
        return ANSI[index]
    if index < 232:
        index -= 16
        level = lambda n: 0 if n == 0 else 55 + 40 * n
        return "#%02x%02x%02x" % (level(index // 36), level(index // 6 % 6), level(index % 6))
    grey = 8 + 10 * (index - 232)
    return "#%02x%02x%02x" % (grey, grey, grey)


class Pen:
    def __init__(self):
        self.reset()

    def reset(self):
        self.fg = self.bg = None
        self.bold = self.faint = self.italic = self.underline = self.inverse = False

    def sgr(self, codes):
        codes = [int(c or 0) for c in codes.replace(":", ";").split(";")]
        while codes:
            c = codes.pop(0)
            if c == 0: self.reset()
            elif c == 1: self.bold = True
            elif c == 2: self.faint = True
            elif c == 3: self.italic = True
            elif c == 4: self.underline = True
            elif c == 7: self.inverse = True
            elif c == 22: self.bold = self.faint = False
            elif c == 23: self.italic = False
            elif c == 24: self.underline = False
            elif c == 27: self.inverse = False
            elif c in (38, 48):
                if codes.pop(0) == 5: colour = xterm(codes.pop(0))
                else: colour = "#%02x%02x%02x" % tuple(codes.pop(0) for _ in range(3))
                if c == 38: self.fg = colour
                else: self.bg = colour
            elif 30 <= c <= 37: self.fg = ANSI[c - 30]
            elif 90 <= c <= 97: self.fg = ANSI[c - 82]
            elif 40 <= c <= 47: self.bg = ANSI[c - 40]
            elif 100 <= c <= 107: self.bg = ANSI[c - 92]
            elif c == 39: self.fg = None
            elif c == 49: self.bg = None

    def cell(self, text):
        fg, bg = self.fg or FOREGROUND, self.bg
        if self.inverse:
            fg, bg = bg or BACKGROUND, fg
        return {"t": text, "f": fg, "b": bg, "w": self.bold, "o": self.faint, "i": self.italic, "u": self.underline}


TOKEN = re.compile(r"\x1b\[([0-9;:?]*)([A-Za-z])|([^\x1b])", re.S)


def cells(styled):
    grid = []
    for line in styled.rstrip("\n").split("\n"):
        pen, row = Pen(), []
        for args, final, char in TOKEN.findall(line):
            if final == "m":
                pen.sgr(args)
            elif char and (unicodedata.combining(char) or char in "\u200d\ufe0f"):
                row[-1]["t"] += char
            elif char:
                row.append(pen.cell(char))
                if unicodedata.east_asian_width(char) == "W":
                    row.append(pen.cell(" "))
        grid.append(row)
    return grid


PAGE = """<!doctype html><meta charset="utf-8"><style>html,body{margin:0;background:transparent}canvas{display:block}</style>
<canvas id="c"></canvas><script>
const {grid, cols, rows, bg, bar, title} = DATA
const W = 9, H = 20, S = 2, PAD = 10, BAR = 34, R = 11
const w = cols * W + PAD * 2, h = rows * H + PAD * 2 + BAR
const c = document.getElementById('c'); c.width = w * S; c.height = h * S; c.style.width = w + 'px'
const x = c.getContext('2d'); x.scale(S, S)
document.fonts.load('15px "JetBrains Mono"').then(() => {
  x.beginPath(); x.roundRect(0, 0, w, h, R); x.clip()
  x.fillStyle = bg; x.fillRect(0, 0, w, h)
  x.fillStyle = bar; x.fillRect(0, 0, w, BAR)
  ;['#EC6A5E', '#F4BF4F', '#61C554'].forEach((colour, i) => {
    x.fillStyle = colour; x.beginPath(); x.arc(20 + i * 20, BAR / 2, 6, 0, 7); x.fill()
  })
  x.fillStyle = '#9AA5A3'; x.font = '600 13px -apple-system, sans-serif'; x.textBaseline = 'middle'; x.fillText(title, 82, BAR / 2 + 1)
  const at = (r, k) => [PAD + k * W, BAR + PAD + r * H]
  grid.forEach((row, r) => row.forEach((cell, k) => {
    if (cell && cell.b) { const [X, Y] = at(r, k); x.fillStyle = cell.b; x.fillRect(X, Y, W + .5, H + .5) }
  }))
  const arms = {'─': 'lr', '│': 'ud', '┌': 'rd', '┐': 'ld', '└': 'ru', '┘': 'lu', '├': 'udr', '┤': 'udl', '┬': 'lrd', '┴': 'lru', '┼': 'lrud'}
  const arcs = {'╭': [1, 1], '╮': [-1, 1], '╰': [1, -1], '╯': [-1, -1]}
  const lefts = {'█': 8, '▉': 7, '▊': 6, '▋': 5, '▌': 4, '▍': 3, '▎': 2, '▏': 1}
  grid.forEach((row, r) => row.forEach((cell, k) => {
    if (!cell || cell.t === ' ') return
    const [X, Y] = at(r, k), cx = X + W / 2, cy = Y + H / 2, t = cell.t
    x.globalAlpha = cell.o ? .6 : 1
    x.fillStyle = x.strokeStyle = cell.f; x.lineWidth = 1.2
    if (arms[t]) {
      x.beginPath()
      for (const a of arms[t]) { x.moveTo(cx, cy); x.lineTo(a == 'l' ? X : a == 'r' ? X + W : cx, a == 'u' ? Y : a == 'd' ? Y + H : cy) }
      x.stroke()
    } else if (arcs[t]) {
      const [dx, dy] = arcs[t]
      x.beginPath(); x.moveTo(cx + dx * W / 2, cy); x.arcTo(cx, cy, cx, cy + dy * H / 2, 4.5); x.lineTo(cx, cy + dy * H / 2); x.stroke()
    } else if (lefts[t]) {
      x.fillRect(X, Y, W * lefts[t] / 8, H + .5)
    } else {
      x.font = `${cell.i ? 'italic ' : ''}${cell.w ? 700 : 400} 15px "JetBrains Mono", "JetBrainsMono Nerd Font", Menlo, monospace`
      x.textBaseline = 'alphabetic'; x.fillText(t, X, Y + 15)
    }
    if (cell.u) x.fillRect(X, Y + H - 2, W, 1)
    x.globalAlpha = 1
  }))
  document.title = 'drawn'
})
</script>"""


def draw(styled, to, scratch):
    grid = cells(styled)
    data = json.dumps({"grid": grid, "cols": COLS, "rows": len(grid), "bg": BACKGROUND, "bar": TITLE_BAR, "title": "linatui"})
    page = scratch / f"{to.stem}.html"
    page.write_text(PAGE.replace("DATA", data, 1))
    width, height = COLS * 9 + 20, len(grid) * 20 + 54
    subprocess.run(
        [CHROME, "--headless=new", "--disable-gpu", f"--user-data-dir={scratch / f'chrome-{to.stem}'}", "--no-first-run",
         "--hide-scrollbars", "--force-device-scale-factor=2", "--default-background-color=00000000",
         "--virtual-time-budget=3000", f"--window-size={width},{height}", f"--screenshot={to}", page.as_uri()],
        check=True, capture_output=True, timeout=60,
    )
    print(to.relative_to(ROOT))


def shoot(name, fixture, scratch):
    rows, keys = SHOTS[name]
    styled = subprocess.run(
        [ROOT / "target/debug/linatui", "render", "--format", "ansi", "--fixture", fixture,
         "--width", str(COLS), "--height", str(rows), "--keys", keys],
        check=True, capture_output=True, text=True,
    ).stdout
    draw(styled, OUT / f"{name}.png", scratch)


def main():
    wanted = sys.argv[1:] or list(SHOTS)
    subprocess.run(["cargo", "build", "-q"], cwd=ROOT, check=True)
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as directory:
        scratch = Path(directory)
        fixture = scratch / "fixture.json"
        fixture.write_text(json.dumps(recent(json.loads((ROOT / "fixtures/dans-donuts.json").read_text().replace("eggplant", "doughnut")))))
        with ThreadPoolExecutor(3) as pool:
            list(pool.map(lambda name: shoot(name, fixture, scratch), wanted))


if __name__ == "__main__":
    main()
