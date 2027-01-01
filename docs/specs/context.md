# Context: old Python app

This file describes the old app. Read it before you port code.
The old files are read only. Do not change them.

## Files

| File | Lines (approx.) | Role |
|---|---|---|
| `yt_grab.py` | 23 KB | Main flow and screens |
| `engine.py` | 270 | yt-dlp command building, download jobs, search, metadata, lyrics, updates |
| `store.py` | 95 | `data.json`, stats, badges, tips |
| `extras.py` | 175 | Chime, toast, desktop shortcut and icon, CSV, phone share, QR, shutdown |
| `ui.py` | 11 KB | ANSI terminal themes (Notion style) |
| `yt_grab.bat` | 1 line | Starts `python yt_grab.py` |

The old app needs Python 3. It also needs `yt-dlp` and `ffmpeg` on PATH.

## Old architecture

```
yt_grab.py  (screens, key input, progress view)
   |
   +-- engine.py   build_cmd(), Job (subprocess + reader thread), search, meta, update
   +-- store.py    load/save data.json, record() history + stats + badges, tips
   +-- extras.py   chime, toast (PowerShell), shortcut, CSV, share server, QR, shutdown
```

- Each link runs as one `yt-dlp` subprocess. This is a `Job`.
- A reader thread reads the stdout of each subprocess.
- The reader parses special lines with the prefixes `T|`, `F|`, and `P|`.
- The UI polls `Job.poll()` on a timer. `poll()` also handles retries.
- Pause uses `NtSuspendProcess` and `NtResumeProcess` through `ctypes`.
- Subprocesses start with `CREATE_NO_WINDOW` (`0x08000000`).

## yt-dlp command (port of `engine.py:build_cmd`)

The function takes `exe`, `url`, `cfg`, and a `force` flag.
`cfg` has `opts` (options), `mode`, `out_dir`, `quality`, `archive`, and `items`.

### Fixed flags (always present)

```
--newline --progress --color never --no-warnings
-N 8
--http-chunk-size 10M
--retries 10 --fragment-retries 10 --extractor-retries 3
--yes-playlist | --no-playlist        (from opts.playlist)
-P <out_dir>
-o <folder><naming template>.%(ext)s  (+ naming flags)
--print "before_dl:T|%(playlist_index|)s|%(n_entries|)s|%(title)s"
--print "after_move:F|%(webpage_url)s|%(filepath)s|%(title)s"
--progress-template "download:P|%(progress._percent_str)s|%(progress._speed_str)s|%(progress._eta_str)s|%(progress.speed)s"
```

### Folder prefix (from `opts.sort`)

| `opts.sort` | Folder prefix |
|---|---|
| `channel` | `%(channel,uploader|Unknown)s/` |
| `format` | `<MODE upper>/` (for example `MP3/`) |
| other | none |

### Naming table (`NAMING`)

Key: label | output template | split titles | extra flags

| Key | Label | Output template | Split | Extra flags |
|---|---|---|---|---|
| `youtube` | Like YouTube | `%(title)s` | no | none (default) |
| `song` | Song only | `%(song,title)s` | yes | none |
| `artist_song` | Artist - Song | `%(artist,channel,uploader|Unknown)s - %(song,title)s` | yes | none |
| `song_artist` | Song - Artist | `%(song,title)s - %(artist,channel,uploader|Unknown)s` | yes | none |
| `channel_title` | Channel - Title | `%(channel,uploader|Unknown)s - %(title)s` | no | none |
| `numbered` | 01 - Title | `%(playlist_index&{} - |)s%(title)s` | no | none |
| `date_title` | Date - Title | `%(upload_date>%Y-%m-%d)s - %(title)s` | no | none |
| `title_id` | Title [id] | `%(title)s [%(id)s]` | no | none |
| `safe` | Safe filenames | `%(title)s` | no | `--restrict-filenames` |

Note: `numbered` uses `{}` in the template. The old code does not fill `{}`. Check this during the port.

### Mode branches

**Audio** (`mp3`, `m4a`, `flac`, `wav`, `opus`):

```
-x --audio-format <mode>
--audio-quality <quality or 0>           (mp3 only)
--postprocessor-args "ExtractAudio:-af loudnorm=I=-16:TP=-1.5:LRA=11"   (if normalize)
--embed-thumbnail --embed-metadata --convert-thumbnails jpg              (if extras and mode != wav)
```

**GIF**:

```
-f "bv*[height<=360]/b[height<=360]/b"
--recode-video gif
--postprocessor-args "VideoConvertor:-vf fps=12,scale=320:-1:flags=lanczos"
```

**Video** (`mp4` and others):

```
-f "bv*[height<=Q]+ba/b[height<=Q]"      (Q = quality, if set)
-f "bv*+ba/b"                             (if no quality)
-S "ext:mp4:m4a"
--merge-output-format mp4
--write-subs --sub-langs "en.*" --embed-subs --embed-thumbnail --convert-thumbnails jpg   (if extras)
```

### Option flags (from `opts`)

| Option | Flags added |
|---|---|
| `trim` (for example `1:05-2:30`) | `--download-sections "*<trim>" --force-keyframes-at-cuts` |
| `limit` | `--limit-rate <limit>` |
| `cookies` (browser name) | `--cookies-from-browser <browser>` |
| `sponsor` | `--sponsorblock-remove sponsor,selfpromo,intro,outro` |
| `chapters` | `--split-chapters -o "chapter:<folder>%(title)s - %(section_number)02d %(section_title)s.%(ext)s"` |
| `clean` or naming split | `--replace-in-metadata title <CLEAN_TITLE> ""` |
| naming split | `--parse-metadata "title:(?P<artist>.+?)\s+[-–—]\s+(?P<song>.+)"` |
| `dedupe` and not `force` | `--download-archive <cfg.archive>` |
| `items[url]` | `--playlist-items <value>` |

`CLEAN_TITLE` is this regex:

```
(?i)\s*[\(\[][^\)\]]*(?:official|lyric|audio|video|visuali[sz]er|\bmv\b|\bhd\b|\bhq\b|4k)[^\)\]]*[\)\]]
```

The URL is always the last argument.

## Job behavior (port of `engine.py:Job`)

- A job starts one subprocess. `stdout` and `stderr` are merged. Text is UTF-8 with replacement.
- Line prefixes:
  - `T|idx|n|title`: sets the title and position (`idx/n`).
  - `F|page_url|filepath|title`: adds a finished file. Duplicate paths are ignored.
  - `P|pct|speed|eta|raw_speed`: sets progress. `pct` has a trailing `%`. Speed and ETA `NA`, `Unknown`, or empty show as `--`. `raw_speed` goes into a rolling window of 14 values.
  - Any line that contains `ERROR` sets the error text.
- Retry: after the process ends with a non-zero code, retry if:
  - the attempt count is below 3, and
  - the error text has no word from `FATAL`.
  - Wait 1 second before a retry.
- `FATAL` words: `private video`, `unavailable`, `not available`, `sign in`, `copyright`, `unsupported url`, `members-only`, `login required`, `rate-limit`.
- Skipped: the job ends OK but wrote no file (for example, an archive hit).
- Pause: suspend the process. Resume: resume it. Kill: resume first if paused, then kill.

## Other yt-dlp helpers (port of `engine.py`)

| Function | Command | Notes |
|---|---|---|
| `find_ytdlp` | `which yt-dlp`, then WinGet package glob | New app: bundled exe first, then PATH |
| `search(query, count=5)` | `--flat-playlist --print "%(id)s\t%(duration_string)s\t%(channel)s\t%(title)s" ytsearch5:<query>` | Timeout 60 s. Rows: url, dur, channel, title |
| `meta(url)` | `--no-playlist --skip-download --print "%(id)s\t%(title)s\t%(channel)s\t%(duration)s\t%(duration_string)s"` | Timeout 45 s. Returns None if fields are missing |
| `playlist_titles(url)` | `--flat-playlist --yes-playlist --print "%(playlist_index)s\t%(title)s"` | Timeout 90 s |
| `channel_latest(url, 8)` | `--flat-playlist --playlist-end 8 --print "%(id)s\t%(title)s"` | Timeout 90 s |
| `update_ytdlp` | `yt-dlp --update-to nightly`, then `winget upgrade --id yt-dlp.yt-dlp -e` | Timeout 120 s, then 300 s. Last line is the result |

All helper calls pass `--no-warnings`.

Thumbnail: `https://i.ytimg.com/vi/<id>/mqdefault.jpg`, User-Agent `yt-grab`.

Lyrics: `https://lrclib.net/api/search?q=<title without (...) and [...]>`.
Take the first result with `syncedLyrics`, or else `plainLyrics`.
Write it as `<audio file base>.lrc` in UTF-8.

## `data.json` format (port of `store.py`)

Location: `%APPDATA%\yt_grab\data.json`. If `APPDATA` is not set, the app uses the home folder.
Encoding: UTF-8. Indent: 1 space (`json.dump(indent=1)`).

Other files in the same folder: `archive_<mode>.txt` (one per format, used by `--download-archive`).

### Top-level keys and defaults

```json
{
  "theme": "dark",
  "chime": "soft",
  "history": [],
  "presets": [],
  "channels": [],
  "badges": [],
  "opts": {
    "playlist": false,
    "extras": false,
    "dedupe": true,
    "clean": false,
    "sponsor": false,
    "chapters": false,
    "lyrics": false,
    "normalize": false,
    "sort": "",
    "cookies": "",
    "dest": "",
    "parallel": 3,
    "limit": "",
    "naming": "youtube",
    "preview": false,
    "trim": "",
    "shutdown": false
  },
  "stats": {
    "files": 0,
    "bytes": 0,
    "streak": 0,
    "last_day": "",
    "playlists": 0
  }
}
```

### Load rules

- Start from the defaults.
- For each key in the file:
  - If both values are objects, merge the file object into the default object (one level).
  - Otherwise, replace the default value.
- If the file is missing or not valid JSON, use the defaults.

### Save rules

- Remove `trim` and `shutdown` from `opts` before saving. These two options are session only.
- Write the whole object.

### History entry

`history` holds every entry, with no limit. The newest entry is first.
Each entry has these keys (from `Job.files` plus `record()`):

| Key | Type | Source |
|---|---|---|
| `url` | string | `F|` line, `webpage_url` |
| `path` | string | `F|` line, `filepath` |
| `title` | string | `F|` line |
| `fmt` | string | `mode.upper()`, for example `MP3` |
| `date` | string | `YYYY-MM-DD` (today) |
| `size` | integer | file size in bytes (0 if the file is missing) |

### Stats rules (`record()`)

For each finished file:

- `stats.files` += 1
- `stats.bytes` += file size
- `stats.playlists` += number of playlists in this batch

Streak:

- If there are files and `last_day` is not today:
  - If `last_day` is yesterday, `streak` += 1. Otherwise `streak` = 1.
  - `last_day` = today.

Badges: each rule below unlocks once. Unlocked names are added to `badges`.

| Badge | Rule |
|---|---|
| First grab | `files >= 1` |
| 10 files | `files >= 10` |
| 100 files | `files >= 100` |
| 500 files | `files >= 500` |
| 3 day streak | `streak >= 3` |
| 7 day streak | `streak >= 7` |
| 30 day streak | `streak >= 30` |
| Playlist pro | `playlists >= 1` |
| 1 GB saved | `bytes >= 1024^3` |

### Fields not defined in `store.py`

- `presets`: list. The item shape is set in `yt_grab.py`. Check that file before you port. This is not yet verified.
- `channels`: list. The item shape is set in `yt_grab.py`. Not yet verified.

## Other behavior to port (from `extras.py`)

- Chimes: `soft` (880, 1175, 1568 Hz), `arcade`, `bell`, `silent`. Failure tone: 330 Hz then 247 Hz.
- Toast: PowerShell balloon tip, 5 seconds. Replace with a native toast.
- Icon: 256 px PNG, blue gradient rounded square, white download arrow. The old app writes `grab.ico`.
- CSV export: header `date,format,title,size_bytes,url,file`. Encoding UTF-8 with BOM.
- Share server: serves only the chosen files. Route: `/<token>/` for the index and `/<token>/<file name>` for each file. Token is 6 random bytes (URL-safe). Binds to all interfaces, on a free port. Index URL uses the local IP.
- QR code: border 2. Half-block text in the old app. The new app draws a bitmap.
- Shutdown: `shutdown /s /t 60`. Cancel: `shutdown /a`.

## Old theme and tokens

Theme tokens are in `ui.py` (`THEMES`). The new app copies these values exactly. Check `ui.py` during the theme port.

## Old-to-new mapping (short)

| Old | New crate and file |
|---|---|
| `engine.py:build_cmd`, `NAMING` | `crates/core/src/cmd.rs` |
| `engine.py:Job`, `set_paused` | `crates/core/src/job.rs` |
| `engine.py` helpers, update | `crates/core/src/ytdlp.rs` |
| `engine.py:fetch_lyrics` | `crates/core/src/lyrics.rs` |
| `store.py` | `crates/core/src/store.rs` |
| `extras.py` share, QR | `crates/core/src/share.rs` |
| `extras.py` chime, toast, shortcut, CSV, shutdown | `crates/core/src/system.rs` |
| `yt_grab.py`, `ui.py` | `crates/app/` (Slint UI, later) |
