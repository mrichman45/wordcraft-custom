# WordCraft Plus

WordCraft Plus is [WordCraft](https://github.com/storytold/wordcraft) with extra features. It installs
beside the official WordCraft and keeps its own settings in `~/.config/wordcraft-plus`.

## What it adds

- **Saved headers and footers**: Insert › Header/Footer › *Save Selection to Header Gallery…*.
  Saved ones appear at the top of the Header/Footer menus, grouped by category, with a preview.
  On first launch it copies the headers saved in the official WordCraft.
- **Delete Cells** as in Word: Backspace over some cells, right-click › Delete Cells…, or
  Table Layout › Delete › Delete Cells… (shift left / shift up / entire row / entire column).
- **Backspace over rows plus the line below a table** deletes the rows instead of emptying them.
- **New rows match the table**: they keep the paragraph formatting of the row they come from.
- **Column widths stay sane**: no column narrower than its longest word, and typed widths
  don't push a table past the margins.
- **`install-office-fonts`**: installs the fonts copied from Windows (`C:\Windows\Fonts` and Office's
  `%LOCALAPPDATA%\Microsoft\FontCache\4\CloudFonts`) under their real names.

## Install (Arch / CachyOS)

```
mkdir -p ~/builds/wordcraft-plus && cd ~/builds/wordcraft-plus
curl -LO https://raw.githubusercontent.com/mrichman45/wordcraft-plus/plus/packaging/arch/PKGBUILD
curl -LO https://raw.githubusercontent.com/mrichman45/wordcraft-plus/plus/packaging/arch/wordcraft-plus-update
makepkg -si
```

## Updating

- **Your computers:** right-click WordCraft Plus in the app menu › *Update WordCraft Plus*
  (or run `wordcraft-plus-update`). It rebuilds only when a newer `plus-v…` release exists.
- **When WordCraft releases a new version:** in a clone of this repo run `tools/sync-upstream`.
  It merges the release, tags it `plus-vX.Y.Z` and pushes; then update each computer.

The `plus` branch holds WordCraft Plus; `main` mirrors the official WordCraft. GitHub Actions
should stay off in this fork (WordCraft's own workflows would run nightly builds).
