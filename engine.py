"""yt-dlp wrapper: command building, download jobs, search, metadata, lyrics, updates."""
import ctypes
import glob
import json
import os
import re
import shutil
import subprocess
import threading
import time
import urllib.parse
import urllib.request
from collections import deque

AUDIO = {"mp3", "m4a", "flac", "wav", "opus"}
PROGRESS = "download:P|%(progress._percent_str)s|%(progress._speed_str)s|%(progress._eta_str)s|%(progress.speed)s"
CLEAN_TITLE = r"(?i)\s*[\(\[][^\)\]]*(?:official|lyric|audio|video|visuali[sz]er|\bmv\b|\bhd\b|\bhq\b|4k)[^\)\]]*[\)\]]"
FATAL = ("private video", "unavailable", "not available", "sign in", "copyright", "unsupported url", "members-only", "login required", "rate-limit")
NO_WINDOW = 0x08000000
ARTIST = "%(artist,channel,uploader|Unknown)s"
# key: (label, output template, splits "Artist - Song" titles, extra yt-dlp flags)
NAMING = {
    "youtube": ("Like YouTube", "%(title)s", False, []),
    "song": ("Song only", "%(song,title)s", True, []),
    "artist_song": ("Artist - Song", ARTIST + " - %(song,title)s", True, []),
    "song_artist": ("Song - Artist", "%(song,title)s - " + ARTIST, True, []),
    "channel_title": ("Channel - Title", "%(channel,uploader|Unknown)s - %(title)s", False, []),
    "numbered": ("01 - Title", "%(playlist_index&{} - |)s%(title)s", False, []),
    "date_title": ("Date - Title", "%(upload_date>%Y-%m-%d)s - %(title)s", False, []),
    "title_id": ("Title [id]", "%(title)s [%(id)s]", False, []),
    "safe": ("Safe filenames", "%(title)s", False, ["--restrict-filenames"]),
}
SPLIT_TITLE = r"title:(?P<artist>.+?)\s+[-–—]\s+(?P<song>.+)"


def find_ytdlp():
    exe = shutil.which("yt-dlp")
    if exe:
        return exe
    hits = glob.glob(os.path.expandvars(r"%LOCALAPPDATA%\Microsoft\WinGet\Packages\yt-dlp.yt-dlp*\yt-dlp.exe"))
    return hits[0] if hits else None


def is_playlist(url):
    return "list=" in url or "/playlist" in url


def build_cmd(exe, url, cfg, force=False):
    o, mode = cfg["opts"], cfg["mode"]
    folder = {"channel": "%(channel,uploader|Unknown)s/", "format": f"{mode.upper()}/"}.get(o["sort"], "")
    _, name, splits, name_flags = NAMING.get(o["naming"], NAMING["youtube"])
    cmd = [exe, "--newline", "--progress", "--color", "never", "--no-warnings",
           "-N", "8", "--http-chunk-size", "10M", "--retries", "10", "--fragment-retries", "10", "--extractor-retries", "3",
           "--yes-playlist" if o["playlist"] else "--no-playlist",
           "-P", cfg["out_dir"], "-o", folder + name + ".%(ext)s", *name_flags,
           "--print", "before_dl:T|%(playlist_index|)s|%(n_entries|)s|%(title)s",
           "--print", "after_move:F|%(webpage_url)s|%(filepath)s|%(title)s",
           "--progress-template", PROGRESS]
    if mode in AUDIO:
        cmd += ["-x", "--audio-format", mode]
        if mode == "mp3":
            cmd += ["--audio-quality", cfg["quality"] or "0"]
        if o["normalize"]:
            cmd += ["--postprocessor-args", "ExtractAudio:-af loudnorm=I=-16:TP=-1.5:LRA=11"]
        if o["extras"] and mode != "wav":
            cmd += ["--embed-thumbnail", "--embed-metadata", "--convert-thumbnails", "jpg"]
    elif mode == "gif":
        cmd += ["-f", "bv*[height<=360]/b[height<=360]/b", "--recode-video", "gif",
                "--postprocessor-args", "VideoConvertor:-vf fps=12,scale=320:-1:flags=lanczos"]
    else:
        cmd += ["-f", f"bv*[height<={cfg['quality']}]+ba/b[height<={cfg['quality']}]" if cfg["quality"] else "bv*+ba/b",
                "-S", "ext:mp4:m4a", "--merge-output-format", "mp4"]
        if o["extras"]:
            cmd += ["--write-subs", "--sub-langs", "en.*", "--embed-subs", "--embed-thumbnail", "--convert-thumbnails", "jpg"]
    if o["trim"]:
        cmd += ["--download-sections", "*" + o["trim"], "--force-keyframes-at-cuts"]
    if o["limit"]:
        cmd += ["--limit-rate", o["limit"]]
    if o["cookies"]:
        cmd += ["--cookies-from-browser", o["cookies"]]
    if o["sponsor"]:
        cmd += ["--sponsorblock-remove", "sponsor,selfpromo,intro,outro"]
    if o["chapters"]:
        cmd += ["--split-chapters", "-o", "chapter:" + folder + "%(title)s - %(section_number)02d %(section_title)s.%(ext)s"]
    if o["clean"] or splits:
        cmd += ["--replace-in-metadata", "title", CLEAN_TITLE, ""]
    if splits:
        cmd += ["--parse-metadata", SPLIT_TITLE]
    if o["dedupe"] and not force:
        cmd += ["--download-archive", cfg["archive"]]
    if cfg.get("items", {}).get(url):
        cmd += ["--playlist-items", cfg["items"][url]]
    return cmd + [url]


def _process_handle(proc):
    return ctypes.windll.kernel32.OpenProcess(0x1F0FFF, False, proc.pid)


def set_paused(proc, paused):
    handle = _process_handle(proc)
    if handle:
        (ctypes.windll.ntdll.NtSuspendProcess if paused else ctypes.windll.ntdll.NtResumeProcess)(handle)
        ctypes.windll.kernel32.CloseHandle(handle)


class Job:
    """One link downloading in a yt-dlp subprocess, with automatic retries."""

    def __init__(self, exe, url, cfg, force=False):
        self.url, self.cmd = url, build_cmd(exe, url, cfg, force)
        self.title = urllib.parse.urlparse(url).netloc or url
        self.pos, self.pct, self.shown, self.speed, self.eta, self.err = "", 0.0, 0.0, "--", "--", ""
        self.files, self.speeds = [], deque(maxlen=14)
        self.attempts, self.done, self.ok, self.skipped, self.paused = 0, False, False, False, False
        self.proc = self.thread = None
        self.started = time.time()

    def start(self):
        self.attempts += 1
        self.pct, self.shown = 0.0, 0.0
        self.proc = subprocess.Popen(self.cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
                                     encoding="utf-8", errors="replace", creationflags=NO_WINDOW)
        self.thread = threading.Thread(target=self._read, daemon=True)
        self.thread.start()

    def _read(self):
        for raw in self.proc.stdout:
            line = raw.strip()
            if line.startswith("T|"):
                _, idx, n, title = (line.split("|", 3) + ["", "", ""])[:4]
                self.title, self.pos = title, (f"{idx}/{n}" if idx and n else "")
            elif line.startswith("F|"):
                _, page, path, title = (line.split("|", 3) + ["", "", ""])[:4]
                if not any(f["path"] == path for f in self.files):
                    self.files.append({"url": page, "path": path, "title": title})
            elif line.startswith("P|"):
                _, pct, speed, eta, raw_speed = (line.split("|") + ["", "", "", ""])[:5]
                try:
                    self.pct = float(pct.strip().rstrip("%"))
                except ValueError:
                    pass
                self.speed = speed.strip() if speed.strip() not in ("", "NA", "Unknown") else "--"
                self.eta = eta.strip() if eta.strip() not in ("", "NA", "Unknown") else "--"
                try:
                    self.speeds.append(float(raw_speed))
                except ValueError:
                    pass
            elif "ERROR" in line:
                self.err = line.replace("ERROR:", "").strip()
                if "instagram" in self.url and ("login required" in self.err.lower() or "rate-limit" in self.err.lower()):
                    self.err = "Instagram needs login. Press K in options to pick your browser for cookies."

    def poll(self):
        """True once the job is finished for good (success, skip or out of retries)."""
        if self.done:
            return True
        if self.proc.poll() is None:
            return False
        self.thread.join(timeout=2)
        failed = self.proc.returncode != 0
        if failed and self.attempts < 3 and not any(word in self.err.lower() for word in FATAL):
            time.sleep(1.0)
            self.start()
            return False
        self.ok = not failed
        self.skipped = self.ok and not self.files
        self.done = True
        return True

    def toggle_pause(self):
        if self.done or self.proc.poll() is not None:
            return
        self.paused = not self.paused
        set_paused(self.proc, self.paused)

    def kill(self):
        if self.proc and self.proc.poll() is None:
            if self.paused:
                set_paused(self.proc, False)
            self.proc.kill()


def _run(exe, args, timeout=60):
    try:
        res = subprocess.run([exe, "--no-warnings", *args], capture_output=True, text=True, encoding="utf-8",
                             errors="replace", timeout=timeout, creationflags=NO_WINDOW)
        return res.stdout
    except (OSError, subprocess.TimeoutExpired):
        return ""


def search(exe, query, count=5):
    rows = []
    for line in _run(exe, ["--flat-playlist", "--print", "%(id)s\t%(duration_string)s\t%(channel)s\t%(title)s",
                           f"ytsearch{count}:{query}"]).splitlines():
        parts = line.split("\t")
        if len(parts) == 4:
            rows.append({"url": "https://www.youtube.com/watch?v=" + parts[0], "dur": parts[1], "channel": parts[2], "title": parts[3]})
    return rows


def meta(exe, url):
    parts = _run(exe, ["--no-playlist", "--skip-download", "--print",
                       "%(id)s\t%(title)s\t%(channel)s\t%(duration)s\t%(duration_string)s", url], 45).strip().split("\t")
    if len(parts) != 5:
        return None
    try:
        seconds = float(parts[3])
    except ValueError:
        seconds = 0
    return {"id": parts[0], "title": parts[1], "channel": parts[2], "seconds": seconds, "dur": parts[4]}


def playlist_titles(exe, url):
    titles = []
    for line in _run(exe, ["--flat-playlist", "--yes-playlist", "--print", "%(playlist_index)s\t%(title)s", url], 90).splitlines():
        parts = line.split("\t", 1)
        if len(parts) == 2:
            titles.append(parts[1])
    return titles


def channel_latest(exe, url, count=8):
    rows = []
    for line in _run(exe, ["--flat-playlist", "--playlist-end", str(count), "--print", "%(id)s\t%(title)s", url], 90).splitlines():
        parts = line.split("\t", 1)
        if len(parts) == 2:
            rows.append({"url": "https://www.youtube.com/watch?v=" + parts[0], "title": parts[1]})
    return rows


def thumbnail_bytes(video_id):
    try:
        req = urllib.request.Request(f"https://i.ytimg.com/vi/{video_id}/mqdefault.jpg", headers={"User-Agent": "yt-grab"})
        return urllib.request.urlopen(req, timeout=8).read()
    except OSError:
        return b""


def fetch_lyrics(title, path):
    """Saves synced lyrics next to the audio file using the free lrclib.net service. True on success."""
    try:
        query = urllib.parse.quote(re.sub(r"\(.*?\)|\[.*?\]", "", title).strip())
        req = urllib.request.Request(f"https://lrclib.net/api/search?q={query}", headers={"User-Agent": "yt-grab"})
        results = json.loads(urllib.request.urlopen(req, timeout=8).read().decode("utf-8"))
        for r in results:
            text = r.get("syncedLyrics") or r.get("plainLyrics")
            if text:
                with open(os.path.splitext(path)[0] + ".lrc", "w", encoding="utf-8") as f:
                    f.write(text)
                return True
    except (OSError, ValueError):
        pass
    return False


def update_ytdlp(exe):
    """Tries yt-dlp's own updater, then winget. Returns a one-line result."""
    out = _run(exe, ["-U"], 120).strip().splitlines()
    last = out[-1] if out else ""
    if last and "error" not in last.lower() and "unable" not in last.lower():
        return last
    try:
        res = subprocess.run(["winget", "upgrade", "--id", "yt-dlp.yt-dlp", "-e", "--accept-source-agreements",
                              "--accept-package-agreements"], capture_output=True, text=True, timeout=300, creationflags=NO_WINDOW)
        lines = [l.strip() for l in res.stdout.splitlines() if l.strip() and not set(l.strip()) <= set("-\\|/ ")]
        return lines[-1] if lines else "winget finished"
    except (OSError, subprocess.TimeoutExpired):
        return "Update failed. Try: winget upgrade yt-dlp.yt-dlp"
