"""Terminal UI toolkit: Notion-style themes, single-key menus, line input, small animations."""
import io
import math
import msvcrt
import os
import random
import shutil
import sys
import time

os.system("")  # turns on ANSI colors in the Windows console
sys.stdout.reconfigure(encoding="utf-8")

THEMES = {
    "dark": dict(bg=(25, 25, 25), text=(232, 232, 232), gray=(155, 155, 155), muted=(105, 105, 105), line=(55, 55, 55),
                 hover=(47, 47, 47), acc=(35, 131, 226), acc_t=(91, 163, 245), blue=((28, 50, 80), (91, 163, 245)),
                 green=((27, 58, 44), (77, 171, 154)), red=((74, 36, 36), (255, 115, 105)), gray_p=((55, 55, 55), (155, 155, 155))),
    "light": dict(bg=(255, 255, 255), text=(55, 53, 47), gray=(120, 119, 116), muted=(170, 170, 168), line=(233, 233, 231),
                  hover=(241, 241, 239), acc=(35, 131, 226), acc_t=(35, 131, 226), blue=((211, 229, 239), (24, 51, 71)),
                  green=((219, 237, 219), (28, 56, 41)), red=((255, 226, 221), (93, 23, 21)), gray_p=((227, 226, 224), (50, 48, 44))),
    "mocha": dict(bg=(31, 27, 24), text=(233, 224, 214), gray=(170, 155, 140), muted=(120, 108, 98), line=(62, 55, 49),
                  hover=(48, 42, 38), acc=(217, 115, 13), acc_t=(255, 163, 68), blue=((66, 44, 24), (255, 163, 68)),
                  green=((38, 56, 34), (143, 196, 110)), red=((74, 36, 36), (255, 115, 105)), gray_p=((62, 55, 49), (170, 155, 140))),
    "ocean": dict(bg=(13, 23, 36), text=(220, 232, 245), gray=(133, 155, 180), muted=(84, 104, 128), line=(32, 50, 72),
                  hover=(24, 40, 60), acc=(56, 189, 248), acc_t=(125, 211, 252), blue=((14, 52, 80), (125, 211, 252)),
                  green=((14, 60, 56), (94, 234, 212)), red=((74, 30, 40), (251, 113, 133)), gray_p=((32, 50, 72), (133, 155, 180))),
}
THEME_NAMES = list(THEMES)
BOLD, STRIKE = "\x1b[1m", "\x1b[9m"
HIDE, SHOW = "\x1b[?25l", "\x1b[?25h"
SPIN = "⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏"
PAD = "    "
T = {}  # active theme, filled by apply_theme


def fg(c):
    return f"\x1b[38;2;{int(c[0])};{int(c[1])};{int(c[2])}m"


def bg(c):
    return f"\x1b[48;2;{int(c[0])};{int(c[1])};{int(c[2])}m"


def mix(a, b, t):
    return tuple(a[i] + (b[i] - a[i]) * t for i in range(3))


def apply_theme(name):
    T.clear()
    T.update(THEMES[name])
    T["name"] = name
    T["BG"] = bg(T["bg"])
    T["R"] = "\x1b[0m" + T["BG"]  # reset that keeps the page background


apply_theme("dark")


def out(s):
    sys.stdout.write(s)
    sys.stdout.flush()


def paint(name, s, extra=""):
    return f"{extra}{fg(T[name])}{s}{T['R']}"


def txt(s):
    return paint("text", s)


def gray(s):
    return paint("gray", s)


def muted(s):
    return paint("muted", s)


def acc(s):
    return paint("acc_t", s)


def tone(kind, s):
    """Text in a pill's foreground color: blue, green, red or gray."""
    return f"{fg(T['gray_p' if kind == 'gray' else kind][1])}{s}{T['R']}"


def pill(text, kind):
    back, front = T["gray_p" if kind == "gray" else kind]
    return f"{bg(back)}{fg(front)} {text} {T['R']}"


def width():
    return min(76, shutil.get_terminal_size((90, 20)).columns - 8)


def section(label):
    return f"\n{PAD}{paint('muted', label.upper(), BOLD)}\n"


def callout(text, kind):
    back, front = T["gray_p" if kind == "gray" else kind]
    return f"{PAD}{bg(back)}{fg(front)} ▍ {fg(T['text'])}{text}{' ' * max(2, width() - len(text) - 4)}{T['R']}"


def human(n):
    for unit in ("B", "KB", "MB", "GB"):
        if n < 1024 or unit == "GB":
            return f"{n:.0f} {unit}" if unit == "B" else f"{n:.1f} {unit}"
        n /= 1024


def clock(seconds):
    s = int(seconds)
    return f"{s // 3600}:{s // 60 % 60:02d}:{s % 60:02d}" if s >= 3600 else f"{s // 60}:{s % 60:02d}"


def header(animate=True):
    out(T["BG"] + "\x1b[2J" + HIDE)
    start = time.time()
    while True:
        t = (time.time() - start) / 0.9 if animate else 2
        e = min(1, max(0, t)) ** 0.6
        e2 = min(1, max(0, t - 0.25)) ** 0.6
        r = T["R"]
        out(
            f"\x1b[2;1H{PAD}{fg(mix(T['bg'], T['muted'], e))}Workspace  /  Downloads  /  Grab{r}"
            f"\x1b[4;1H{PAD}{fg(mix(T['bg'], T['acc_t'], e))}{BOLD}▣{r}  {fg(mix(T['bg'], T['text'], e))}{BOLD}Grab media{r}"
            f"\x1b[5;1H{PAD}{fg(mix(T['bg'], T['gray'], e2))}Paste links. Get MP3 or MP4. Nothing else.{r}"
            f"\x1b[7;1H{PAD}{fg(mix(T['bg'], T['line'], e2))}{'─' * int(width() * e2)}{r}"
        )
        if t >= 1.25:
            break
        time.sleep(0.03)
    out("\x1b[9;1H" + SHOW)


def wait_key():
    """One keypress. Special keys (arrows, F-keys) return an empty string."""
    k = msvcrt.getwch()
    if k == "\x03":
        raise KeyboardInterrupt
    if k in ("\x00", "\xe0"):
        msvcrt.getwch()
        return ""
    return k


def item_rows(items, sel=None):
    rows = []
    for i, (name, hint) in enumerate(items):
        on = sel == i
        shade = bg(T["hover"]) if on else ""
        head = fg(T["acc_t"]) + BOLD if on else fg(T["text"])
        rows.append(f"\x1b[2K{PAD}{shade}{pill(i + 1, 'blue' if on else 'gray')}{shade}  {head}{name}{T['R']}{shade}  {fg(T['gray'])}{hint}{' ' * 12}{T['R']}")
    return rows


def pick(items, extras=""):
    """Single-keypress menu. Returns (index, None) or (None, extra_key)."""
    n = len(items)
    out("\n".join(item_rows(items)) + "\n")
    while True:
        k = wait_key().lower()
        if k.isdigit() and 1 <= int(k) <= n:
            out(f"\x1b[{n}A\r" + "\n".join(item_rows(items, int(k) - 1)) + "\n")
            time.sleep(0.2)
            return int(k) - 1, None
        if k and k in extras:
            return None, k


def read_line(prompt, idle=None, on_tab=None):
    """Line editor that works with pasted text. idle() may return lines to print above the prompt."""
    out(prompt + fg(T["text"]))
    buf = []
    while True:
        if not msvcrt.kbhit():
            if idle:
                lines = idle()
                if lines:
                    out("\r\x1b[2K" + "\n".join(lines) + "\n" + prompt + fg(T["text"]) + "".join(buf))
            time.sleep(0.03)
            continue
        ch = msvcrt.getwch()
        if ch == "\x03":
            raise KeyboardInterrupt
        if ch in ("\r", "\n"):
            out(T["R"] + "\n")
            return "".join(buf).strip()
        if ch == "\b":
            if buf:
                buf.pop()
                out("\b \b")
        elif ch in ("\x00", "\xe0"):
            msvcrt.getwch()
        elif ch == "\t" and not buf and on_tab:
            on_tab()
        elif ch >= " ":
            buf.append(ch)
            out(ch)


def spinner_line(label, t):
    return f"\r\x1b[2K{PAD}{acc(SPIN[int(t * 12) % len(SPIN)])}  {gray(label)}"


def bar(shown, cols, t):
    filled = int(cols * shown / 100)
    cells = []
    for i in range(cols):
        if i < filled:
            glow = max(0, 1 - abs(((t * 18) % (cols + 10)) - i) / 5)
            cells.append(f"{fg(mix(T['acc'], (255, 255, 255), glow * 0.45))}━")
        else:
            cells.append(f"{fg(T['line'])}━")
    return "".join(cells) + T["R"]


def spark(values, n=14):
    values = list(values)[-n:]
    top = max(values) if values else 0
    if top <= 0:
        return ""
    return "".join("▁▂▃▄▅▆▇█"[min(7, int(v / top * 7.99))] for v in values)


def confetti(seconds=1.2):
    h, cols = 4, width()
    shades = [T["acc_t"], T["green"][1], T["red"][1], (255, 200, 60), (190, 120, 255)]
    out("\n" * h)
    start = time.time()
    while time.time() - start < seconds:
        out(f"\x1b[{h}A\r")
        for _ in range(h):
            row = "".join(f"{fg(random.choice(shades))}{random.choice('▪▫✦✧•·*')}" if random.random() < 0.12 else " " for _ in range(cols))
            out(f"{PAD}{row}{T['R']}\x1b[K\n")
        time.sleep(0.07)
    out(f"\x1b[{h}A" + "\x1b[2K\n" * h + f"\x1b[{h}A")


def thumb_lines(jpg_bytes, cols=34, rows=8):
    """Half-block color thumbnail. Needs Pillow; returns [] without it."""
    try:
        from PIL import Image
        img = Image.open(io.BytesIO(jpg_bytes)).convert("RGB").resize((cols, rows * 2))
    except Exception:
        return []
    px = img.load()
    return [
        "".join(f"{fg(px[x, 2 * y])}{bg(px[x, 2 * y + 1])}▀" for x in range(cols)) + T["R"]
        for y in range(rows)
    ]


def checklist(titles):
    """Paged tick list. Returns sorted indexes of the ticked rows."""
    per, page, sel = 9, 0, set(range(len(titles)))
    pages = (len(titles) + per - 1) // per

    def lines():
        rows = []
        for i in range(per):
            n = page * per + i
            if n < len(titles):
                box = acc("☑") if n in sel else muted("☐")
                rows.append(f"\x1b[2K{PAD}{pill(i + 1, 'gray')}  {box}  {txt(titles[n][: width() - 14])}")
            else:
                rows.append("\x1b[2K")
        rows.append(f"\x1b[2K{PAD}{muted(f'Page {page + 1}/{pages}   1-9 toggle   N next   B back   A all or none   Enter confirm')}")
        return rows

    out("\n".join(lines()) + "\n")
    while True:
        k = wait_key().lower()
        if k.isdigit() and 1 <= int(k) <= 9 and page * per + int(k) - 1 < len(titles):
            sel ^= {page * per + int(k) - 1}
        elif k == "n":
            page = min(pages - 1, page + 1)
        elif k == "b":
            page = max(0, page - 1)
        elif k == "a":
            sel = set() if sel else set(range(len(titles)))
        elif k in ("\r", " "):
            return sorted(sel)
        else:
            continue
        out(f"\x1b[{per + 1}A\r" + "\n".join(lines()) + "\n")


def history_view(history, selectable):
    """Shows recent downloads. With selectable, 1-9 returns urls to queue again."""
    out("\x1b[9;1H\x1b[J" + section("History"))
    rows = history[:9]
    if not rows:
        out(f"{PAD}{gray('Nothing yet. Your downloads will show up here.')}\n")
    for i, h in enumerate(rows, 1):
        out(f"{PAD}{muted(i)}  {pill(h['fmt'], 'gray')} {txt(h['title'][: width() - 36])}  {gray(h['date'] + ' · ' + human(h['size']))}\n")
    queued = []
    if selectable and rows:
        out(f"\n{PAD}{muted('Press 1-9 to queue a title again, any other key to go back.')}\n")
        while True:
            k = wait_key()
            if k.isdigit() and 1 <= int(k) <= len(rows):
                row = rows[int(k) - 1]
                if row["url"] not in queued:
                    queued.append(row["url"])
                    out(f"{PAD}{acc('☑')}  {gray('Queued ' + row['title'][: width() - 16])}\n")
            else:
                break
    else:
        out(f"\n{PAD}{muted('Press any key to go back.')}\n")
        wait_key()
    return queued


def text_view(title, lines):
    out("\x1b[9;1H\x1b[J" + section(title))
    for line in lines:
        out(f"{PAD}{line}\n")
    out(f"\n{PAD}{muted('Press any key to go back.')}\n")
    wait_key()
