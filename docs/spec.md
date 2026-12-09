# Spec: mediagrab native Windows app

## Purpose

mediagrab downloads audio and video from web links with yt-dlp.
The new version is a native Windows GUI program written in Rust.
It replaces the Python terminal app.
The user does not need Python.

## Users

- One Windows user on a home PC.
- The user pastes links or searches by name.
- The user wants files in a chosen folder, with tags and clean names.

## Feature list

The new app must do all of these things. Each item comes from the Python app.

### Formats

1. Download as MP3, MP4, FLAC, M4A, WAV, OPUS, or GIF clip.
2. MP3 quality can be set.
3. MP4 quality (maximum height) can be set.

### Inputs

4. Paste one or more links into the link box.
5. Drop a .txt file of links into the link box. Each line is a link.
6. Type a song name. The app searches and shows results to pick from.
7. Clipboard watch: copied links queue themselves.

### Playlists and items

8. Download a full playlist, or only one item.
9. Pick playlist items by number before the download starts.
10. Read playlist titles before the download, if the user asks.

### Download options

11. Trim: download only a time range, such as 1:05 to 2:30.
12. Parallel downloads: run N jobs at once. Default is 3.
13. Speed limit: cap the download rate.
14. SponsorBlock: remove sponsor, self-promotion, intro, and outro segments.
15. Chapter split: save each chapter as its own file.
16. Normalize audio volume (loudness target -16 LUFS).
17. Extras: embed thumbnail, metadata, and subtitles.
18. Clean titles: remove text such as "Official Video" or "4K" from titles.
19. Cookies from browser: use the login of a chosen browser.
20. Dedupe: skip files that were already downloaded (archive file per format).
21. Retry: retry a failed job up to 3 times, unless the error is final.
22. Instagram hint: when Instagram asks for login, show how to pick a browser for cookies.

### Naming and folders

23. Nine naming modes:
    Like YouTube, Song only, Artist - Song, Song - Artist, Channel - Title,
    01 - Title, Date - Title, Title [id], and Safe filenames.
24. Sort into folders by channel or by format.
25. Choose the output folder.

### Presets and channels

26. Save a preset. A preset keeps a whole option setup.
27. Load and delete presets.
28. Channel watch: list the latest uploads of a channel. The user picks what to grab.

### Lyrics

29. Save synced lyrics as a .lrc file next to each audio file. Source: lrclib.net.

### History, stats, and badges

30. History: keep the last 200 finished files. Show title, format, date, and size.
31. Export history to CSV (UTF-8 with BOM).
32. Stats: files count, bytes saved, daily streak, and playlist count.
33. Badges: nine unlock rules (see `docs/context.md`). Unlocked badges show as cards.
34. Tip of the day: one tip card per day.

### Sharing

35. Phone share: serve chosen files on the local network under a random token.
36. Show the share link as a QR code.

### Finish actions

37. Shut down the PC when the queue is done. Ask first. Allow cancel.
38. Toast notification when a job finishes or fails.
39. Chime on success or failure. Chime types: soft, arcade, bell, silent.

### Settings and maintenance

40. Theme switch: dark and light.
41. Update yt-dlp from inside the app.
42. Use the bundled yt-dlp and ffmpeg first. Use PATH only as a fallback.
43. Pause and resume a running job (process suspend).
44. Cancel a running job.

### Data

45. Settings and history are stored in `%APPDATA%\yt_grab\data.json`.
46. The new app reads the same file. Old data works without a migration.

## Non-goals

These items are out of scope for this project.

- No Python runtime in the new app.
- No terminal UI. Key menus are removed.
- No confetti effect.
- No tips that name a key.
- No macOS or Linux builds. The app targets Windows only.
- No code signing in this phase.
- No Microsoft Store or winget publishing.
- No auto-update of the mediagrab app itself. The yt-dlp update stays.
- No CI release workflow in this phase.
- No new download sites beyond what yt-dlp supports.
- No cloud sync of settings or history.
- No account system.

## Acceptance

- Each feature in the list above works in the new app on Windows.
- Old `data.json` files load without change.
- Core logic has unit tests that run on Linux.
