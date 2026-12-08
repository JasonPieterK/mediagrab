# Animation spec

This file lists every motion in `mockups/`. Use it to build the same motion in Slint.
The mockups are the reference. Open `mockups/index.html` in a browser to see each motion.

## Rules

1. Move only `transform` and `opacity`. In Slint, animate `x`, `y`, `opacity`, `width` of a clip, or a color.
2. Use the curves below. Do not use the default ease.
3. Keep each motion between 90 ms and 400 ms.
4. Entering and exiting use ease-out. Moving on screen uses ease-in-out or ease-drawer.
5. A motion that can start twice in one second is a transition. It must reverse from its current value.
6. Do not animate an action the user does it 100 times a day (for example, a key press). Hover color change is the only motion allowed there.
7. Reduced motion: remove movement (shift, scale). Keep opacity and color changes. See the last section.

## Curves

| Name | CSS | Slint | Use |
|---|---|---|---|
| ease-out | `cubic-bezier(.23,1,.32,1)` | `cubic-bezier(0.23, 1, 0.32, 1)` | Enter, exit, hover, press |
| ease-in-out | `cubic-bezier(.77,0,.175,1)` | `cubic-bezier(0.77, 0, 0.175, 1)` | Spin, long moves |
| ease-drawer | `cubic-bezier(.32,.72,0,1)` | `cubic-bezier(0.32, 0.72, 0, 1)` | Sliding thumb, nav marker, toast |
| spring | `cubic-bezier(.34,1.56,.64,1)` | `cubic-bezier(0.34, 1.56, 0.64, 1)` | Chip select, toggle thumb, badge |

The spring curve goes past 1 and returns. This gives a small overshoot. No physics engine is needed.

## Motion table

| # | Element | Trigger | Duration | Easing | Property |
|---|---|---|---|---|---|
| 1 | Screen (main area) enter | Screen opens | 320 ms | ease-out | opacity 0 to 1, y +10 px to 0 |
| 2 | Screen (main area) exit | Click on a nav item | 140 ms | ease-out | opacity 1 to 0, x 0 to -6 px |
| 3 | Nav marker | Screen opens | 320 ms | ease-drawer | y from old item to new item |
| 4 | Nav item text | Hover | 140 ms | ease-out | color |
| 5 | Nav item | Press | 120 ms | ease-out | scale 1 to .97 |
| 6 | List and card group enter | Screen opens | 360 ms, +45 ms for each child (max 9 children) | ease-out | opacity 0 to 1, y +8 px to 0 |
| 7 | Theme change | Theme button | 260 ms | ease-out | background, text, border, fill color |
| 8 | Theme icon (sun, moon) | Theme button | 320 ms (opacity 200 ms) | ease-out | rotate +-60 deg, scale .6 to 1, opacity |
| 9 | Button | Hover | 140 ms | ease-out | background color |
| 10 | Button, icon button | Press | 140 ms | ease-out | scale 1 to .97 |
| 11 | Download icon in "Add to queue" | Hover | 200 ms | ease-out | y 0 to +2 px |
| 12 | Link box border | Focus | 160 ms border, 200 ms ring | ease-out | border color, ring opacity |
| 13 | Format chip, fill | Select | 300 ms (opacity 160 ms) | spring | fill scale .7 to 1, opacity 0 to 1 |
| 14 | Format chip, icon | Select | 300 ms | spring | scale 1 to 1.12 |
| 15 | Format chip | Press and release | 90 ms down, 300 ms up | spring | scale 1 to .94 and back |
| 16 | Format chip | Hover (not selected) | 160 ms | ease-out | color, background |
| 17 | Segmented control thumb | Select | 280 ms | ease-drawer | x to the new segment |
| 18 | Toggle track | Switch | 180 ms | ease-out | background color |
| 19 | Toggle thumb | Switch | 280 ms | spring | x 0 to 16 px |
| 20 | Toggle thumb | Press | 120 ms | ease-out | width 16 px to 20 px |
| 21 | List row | Hover | 120 ms | ease-out | background color |
| 22 | Row action buttons | Row hover | 140 ms | ease-out | opacity .55 to 1 |
| 23 | New queue row | Add to queue | 300 ms (opacity 220 ms) | ease-out | row height 0 to full, opacity 0 to 1 |
| 24 | Queue row remove | Cancel, remove, delete preset | 300 ms (opacity 220 ms) | ease-out | row height full to 0, opacity 1 to 0 |
| 25 | Progress bar fill | Each progress update (about 1 per second) | 520 ms | ease-out | scale x (bar width) |
| 26 | Progress bar color | Pause, done, error | 240 ms | ease-out | background color (blue, gray, green, red) |
| 27 | Done check circle | Job completes | 320 ms | ease-out | stroke draw (dash offset 63 to 0) |
| 28 | Done check mark | Job completes | 240 ms, delay 200 ms | ease-out | stroke draw (dash offset 14 to 0) |
| 29 | Status pill | Job state changes | instant swap | none | text and color (see 26 for the bar) |
| 30 | Toast | Job done, action done | 320 ms in, 320 ms out (opacity 220 ms) | ease-drawer | y +16 px to 0, opacity |
| 31 | Update yt-dlp icon | Click | 600 ms | ease-in-out | rotate 0 to 360 deg |
| 32 | Preset row | Load preset | 600 ms | ease-out | background flash, blue to none |
| 33 | Stat number | History opens | 700 ms | ease-out (cubic) | counts from 0 to the value |
| 34 | Stat card | Hover | 220 ms | ease-out | y 0 to -2 px |
| 35 | Badge ring | Hover (unlocked badge only) | 320 ms | spring | scale 1.1, rotate -6 deg |
| 36 | History row | Hover | 120 ms | ease-out | background color |
| 37 | Pause and resume icon | Click | instant swap | none | icon (pause to play) |

## Notes for Slint

- Slint `animate` takes `duration` and `easing`. Use `cubic-bezier(...)` for the curves above.
- Motion 6 (stagger): set `delay` as `45ms * index` on each child. Cap the index at 9.
- Motion 13 and 19: Slint can animate a `scale` or `x` property with the spring curve. Use a separate `Rectangle` for the fill so the text does not scale.
- Motion 23 and 24: animate `height` of the row wrapper. Slint has no layout cost problem at this size.
- Motion 25: set the bar width from a `progress` property and add `animate width`. Do not animate when the value goes down.
- Motion 27 and 28: Slint `Path` has no dash offset. Draw the check with two `Path` elements and animate a clip `width` from 0 to full. Or use a 12-frame image strip.
- Motion 33: use a `Timer` to step the number. It is not an `animate` block.
- Motion 7: Slint animates colors with `animate background`. Add it on each themed item.
- Hover motions run only with a mouse. Slint has no touch hover on Windows desktop, so no gate is needed.

## Reduced motion

Windows setting: Settings, Accessibility, Visual effects, Animation effects (off).
The app must read this setting and use the reduced rules.

| Motion | Reduced rule |
|---|---|
| 1, 2, 6, 23, 24 | Opacity only. No y or x shift. |
| 5, 10, 15, 20 | No scale. Color change stays. |
| 8, 13, 14, 19, 35 | No rotate and no scale. Show the end state, fade only. |
| 17, 3 | Jump to the new place. |
| 27, 28 | Show the finished check at once. |
| 31 | No spin. |
| 33 | Show the final number at once. |
| 25, 26, 30 | Keep. They show a state change. |

In the mockups, the media query `prefers-reduced-motion: reduce` sets `--shift`, `--press`, and `--pop` to the no-motion value.
The script also skips the count-up.
