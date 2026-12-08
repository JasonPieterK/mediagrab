"""Saved settings, history, stats, badges and tips."""
import json
import os
from datetime import date, timedelta

DATA_DIR = os.path.join(os.environ.get("APPDATA", os.path.expanduser("~")), "yt_grab")
DATA_FILE = os.path.join(DATA_DIR, "data.json")
DOWNLOADS = os.path.join(os.path.expanduser("~"), "Downloads")
SESSION_ONLY = ("trim", "shutdown")  # options that are never remembered

DEFAULTS = {
    "theme": "dark", "chime": "soft", "history": [], "presets": [], "channels": [], "badges": [],
    "opts": {"playlist": False, "extras": False, "dedupe": True, "clean": False, "sponsor": False, "chapters": False,
             "lyrics": False, "normalize": False, "sort": "", "cookies": "", "dest": "", "parallel": 3, "limit": "", "naming": "youtube", "preview": False,
             "trim": "", "shutdown": False},
    "stats": {"files": 0, "bytes": 0, "streak": 0, "last_day": "", "playlists": 0},
}

BADGES = [
    ("First grab", lambda s: s["files"] >= 1),
    ("10 files", lambda s: s["files"] >= 10),
    ("100 files", lambda s: s["files"] >= 100),
    ("500 files", lambda s: s["files"] >= 500),
    ("3 day streak", lambda s: s["streak"] >= 3),
    ("7 day streak", lambda s: s["streak"] >= 7),
    ("30 day streak", lambda s: s["streak"] >= 30),
    ("Playlist pro", lambda s: s["playlists"] >= 1),
    ("1 GB saved", lambda s: s["bytes"] >= 1024 ** 3),
]

TIPS = [
    "Press / on the first screen for every action in one list.",
    "Tab in the link box watches your clipboard. Copy links and they queue themselves.",
    "Type a song name instead of a link to search.",
    "Drop a .txt file of links into the link box to queue them all.",
    "P pauses and resumes while downloads run.",
    "Parallel downloads: raise the count in Options with J.",
    "Presets remember a whole setup. Save one with V in Options.",
    "Trim with T in Options, like 1:05-2:30, to keep just a section.",
    "Even out volume with N in Options when tracks sound uneven.",
    "Downloads suddenly failing? Press U on the first screen to update yt-dlp.",
]


def load():
    data = json.loads(json.dumps(DEFAULTS))
    try:
        with open(DATA_FILE, encoding="utf-8") as f:
            saved = json.load(f)
        for key, value in saved.items():
            if isinstance(value, dict) and isinstance(data.get(key), dict):
                data[key].update(value)
            else:
                data[key] = value
    except (OSError, ValueError):
        pass
    return data


def save(data):
    copy = {**data, "opts": {k: v for k, v in data["opts"].items() if k not in SESSION_ONLY}}
    try:
        os.makedirs(DATA_DIR, exist_ok=True)
        with open(DATA_FILE, "w", encoding="utf-8") as f:
            json.dump(copy, f, indent=1)
    except OSError:
        pass


def archive_path(mode):
    os.makedirs(DATA_DIR, exist_ok=True)
    return os.path.join(DATA_DIR, f"archive_{mode}.txt")


def record(data, files, mode, playlists):
    """Adds finished files to history and stats. Returns names of newly unlocked badges."""
    today = date.today()
    st = data["stats"]
    for f in files:
        size = os.path.getsize(f["path"]) if os.path.exists(f["path"]) else 0
        f.update(fmt=mode.upper(), date=today.isoformat(), size=size)
        st["files"] += 1
        st["bytes"] += size
    st["playlists"] += playlists
    data["history"] = (files[::-1] + data["history"])[:200]
    if files and st["last_day"] != today.isoformat():
        st["streak"] = st["streak"] + 1 if st["last_day"] == (today - timedelta(days=1)).isoformat() else 1
        st["last_day"] = today.isoformat()
    fresh = [name for name, test in BADGES if test(st) and name not in data["badges"]]
    data["badges"] += fresh
    save(data)
    return fresh


def tip_of_the_day():
    return TIPS[date.today().toordinal() % len(TIPS)]
