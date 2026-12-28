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

## Automatic updates

```
sudo systemctl enable --now wordcraft-plus-autoupdate.timer
```

Once a day, while plugged in, it checks WordCraft's GitHub. When a new release is out it builds
WordCraft Plus from it with these fixes on top, at low priority, as the build-only user `wcbuild`,
and installs it. Notifications say when it starts, when it's done ("restart WordCraft Plus"), and
if a release clashes with the fixes (the current version is kept). Log: `journalctl -u
wordcraft-plus-autoupdate`; build output: `/var/lib/wordcraft-plus-build/last-build.log`.
Check by hand: `sudo /usr/lib/wordcraft-plus/wordcraft-plus-autoupdate --check`.

## Updating by hand

- **Your computers:** right-click WordCraft Plus in the app menu › *Update WordCraft Plus*
  (or run `wordcraft-plus-update`). It rebuilds only when a newer WordCraft release exists.

The `plus` branch holds WordCraft Plus; `main` mirrors the official WordCraft. GitHub Actions
should stay off in this fork (WordCraft's own workflows would run nightly builds).
