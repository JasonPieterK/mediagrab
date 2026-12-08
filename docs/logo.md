# Logo

Three proposals are in `assets/logo/`. Open `assets/logo/preview.html` to see each one at 256, 64, 32, and 16 px, on light and dark.

Color: Notion blue `#2383E2` (rgb 35, 131, 226). Same blue as `acc` in `ui.py`. White is the second color. No gradient. The old icon had a blue gradient. The new logo is flat, so it works in one color and in the Windows tray.

Method (from the logo-design skill): one clear idea, simple shapes, test at 16 px, test on light and dark.

## Option 1: Arrow into tray (`option-1.svg`)

- A white arrow points down onto a short line. The line is the tray (the saved file).
- Blue rounded square. Corner radius is 23% of the width, like a Windows app tile.
- Lines have the same weight (20 on a 256 grid). Round ends.
- 16 px: the arrow and line are still clear.
- Risk: the shape is common for download apps. The blue square and the same weight make it calm and clean.

## Option 2: m with arrow leg (`option-2.svg`)

- The letter m. The right leg turns into a down arrow.
- One blue line, no tile. It is the most unique of the three.
- 16 px: the arch and the arrow merge. It is hard to read.
- Needs a tile or a bigger size for the tray icon.

## Option 3: Solid arrow in circle (`option-3.svg`)

- A solid white arrow in a blue circle.
- Strong shape. The most readable at 16 px.
- Risk: a circle with a down arrow looks like a generic "download" button, not like a brand.
- A circle does not match the square shape of Windows app icons.

## Recommendation: Option 1

Reasons:

1. It keeps the idea of the old icon (blue rounded square, white download arrow). Users know it.
2. The tile fits the Windows taskbar, Start menu, and installer.
3. It stays clear at 16 px.
4. The mark and the Notion style of the UI use the same weight and corners as the Phosphor Regular icons.

The sidebar of each mockup uses Option 1.

## Next steps (after you choose)

- Make `assets/icon.ico` from the chosen SVG (sizes 16, 24, 32, 48, 64, 256).
- Make a one-color version (white on blue, black on white) for the installer and the tray.
