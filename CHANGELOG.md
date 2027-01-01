# Changelog

## 0.8.13 - 2027-01-01
### Fixed
- YouTube downloads work again after the "not a bot" check. The installer now includes the nightly yt-dlp build, and Update yt-dlp installs it.
- The "not a bot" error shows a short message that says what to do.

## 0.8.12 - 2026-12-31
### New
- The installer includes Deno, a JavaScript runtime that yt-dlp needs for full YouTube support. The download is larger.
### Fixed
- A YouTube "403 Forbidden" is tried again with a fresh link. The last try uses another YouTube client, so it can save a lower quality.

## 0.8.11 - 2026-12-20
### New
- Each finished download has a trash button. It moves the saved file to the Recycle Bin and removes the row.
- Right-click a download for a menu: Open file, Show in folder, Download again, Move to Recycle Bin, Remove from list.
### Fixed
- A video with no sound shows "This video has no sound, so there is no MP3 to save." Before, it showed an ffprobe warning.

## 0.8.10 - 2026-12-20
### Fixed
- A single video link that carries a YouTube Mix list (`list=RD`) downloads one video. Before, it opened the playlist picker.

## 0.8.9 - 2026-12-16
### Fixed
- Finished rows have a Download again button. Before, a link that was already saved showed "Already saved" with no way to get it again.
- Pasting a link whose row is done, or choosing Download again in the Already downloaded dialog, now queues it. Before, nothing happened.

## 0.8.8 - 2026-12-12
### Fixed
- Updates install the new version even while the old one is still closing. Before, the update could run and leave the old version in place.

## 0.8.7 - 2026-12-12
### New
- A bulk manager for the Queue and History: select many rows, then pause, retry, remove, re-download or delete.
- A Start button on the Queue screen.
- More MP3 bitrates (up to 320k, down to 64k) and video heights (4K down to 144p).
- Parallel downloads go up to 32.
- The playlist picker shows a sliding bar while it reads.
### Changed
- Playlist links always download the whole list. The Playlist switch is gone.
- Badges and the streak are removed.
- The Trim hint explains the field.

## 0.8.6 - 2026-12-12
### Fixed
- The app opens again by itself after an update.

## 0.8.5 - 2026-12-12
### New
- The Wrapped card has a new Heatwave look.
### Fixed
- The job detail panel stays on its job when a row above it is removed.
- Channels and Surprise me use your cookies, so login-only channels load.

## 0.8.4 - 2026-12-12
### New
- Updates download a small app-only installer instead of the full one.
- The playlist picker shows a spinner while it reads, and every ticked item becomes its own queue row.
- Wrapped, Share and the filter row fit at small window sizes. Error toasts show a warning icon.
### Fixed
- Settings, schedule, presets and window position survive a restart.
- A scheduled start no longer waits for the next day after a sleep. It starts without the unmetered option.
- Cancel stops a download that was waiting to retry. Quit stops running downloads.
- Updates no longer clear the queue before the download works. The installer no longer deletes a custom install folder.
- Better contrast on light themes. Esc closes every dialog.

## 0.8.3 - 2026-12-12
### New
- Queue rows show the thumbnail, title, channel, length and a link.
- A Cover art option puts the thumbnail in the file as artwork. It is on by default and works without Extras.
### Fixed
- Chip edges draw clean.

## 0.8.2 - 2026-12-11
### Fixed
- Updates resume after a slow or dropped connection instead of stopping.

## 0.8.1 - 2026-12-11
### Changed
- Smooth squircle corners on cards, buttons, chips, dialogs and badges.
### Fixed
- Removed unused tip code.

## 0.8.0 - 2026-12-11
### New
- Drop links or files anywhere on the window. Press Ctrl+K for a command palette.
- Job details with move up and move down, undo for removed items, and skeleton rows while loading.
- Pick an accent color and a text size. The window remembers its size and place.
- Tray icon and a mini player. A "Close to tray" option keeps downloads running.
- History filters by format and date, a prompt before you download a file twice, and a tag and cover editor for audio.
- File name patterns, and a month sort for the save folder.
- Subtitles, audio language, a schedule, a playlist picker, resume after a restart, and channel presets.
- Badges with icons and colors, sound packs, a confetti burst and a sidebar mascot.
- Wrapped: a year summary card you can save as an image. Surprise me picks a random link. A race view for the queue.
- Snow and Sakura themes, and a daily tip.
- Springy animations. Turn them off with "Fun animations" in Options.
### Fixed
- The Fixed chip in the release notes is teal and has icons.
- Downloads use more parallel fragments for single jobs. The app is about 44 percent smaller.

## 0.2.4 - 2026-12-11
### Fixed
- Uninstall removes everything MediaGrab added: its folder, update downloads and temp files. Your settings and history go too, unless you uncheck the box.

## 0.2.3 - 2026-12-11
### New
- The update banner shows a progress bar while the update downloads.
- Release notes show the version date and group changes into New and Fixed.
- A "Don't show again" box turns the release notes off.
### Fixed
- Your settings and history are saved safely. A damaged field no longer resets them.
- Cancel and pause also stop the ffmpeg step.
- "Shut down when done" no longer shuts down after a cancel or an empty run.
- Installing an update asks first when downloads are running.
- Old search results no longer replace newer ones.
- Dropping a large file on the window no longer freezes the app.
- Keyboard and screen reader access for the sidebar, switches and choice rows.
- The phone share dialog no longer closes on a click inside it.
- Better text contrast in all themes.
- The installer closes MediaGrab before it updates files.

## 0.2.2 - 2026-12-10
### Fixed
- Text in input fields is centered.
- The "Update yt-dlp" tooltip is no longer cut off.

## 0.2.1 - 2026-12-10
### New
- YouTube search has pages. Use Previous and Next, or the Left and Right arrow keys.
- The window and taskbar icon follow the theme.
- A "What's new" note shows after each update.

## 0.2.0 - 2026-12-10
### New
- Right-click menu on text inputs: cut, copy, paste, select all, clear.
- Search results show as cards with thumbnails, uploader, views and duration.
- A Browse button picks the output folder.
- The app checks for updates and installs them after a checksum match.
- Keyboard shortcuts, tooltips and focus rings for easier access.
- Finished downloads have "Open file" and "Show in folder" actions.
- Themes change smoothly. New Matcha theme.
- Download history keeps all entries.
