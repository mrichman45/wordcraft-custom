# WordCraft with custom fixes

This repo holds custom fixes for [WordCraft](https://github.com/storytold/wordcraft) on the `plus`
branch. The Arch package `artcraft-wordcraft-custom` builds each official WordCraft release with
these fixes merged on top. It replaces `artcraft-wordcraft-bin` and keeps WordCraft's own name and
settings (`~/.config/wordcraft`).

Fixes: saved header/footer galleries, Delete Cells dialog, Backspace over table rows, new rows keep
paragraph formatting, column width guard, `install-office-fonts`.

## Install

```fish
mkdir -p ~/builds/wordcraft && cd ~/builds/wordcraft
curl -LO https://raw.githubusercontent.com/mrichman45/wordcraft-custom/plus/packaging/arch/PKGBUILD
makepkg -si
sudo systemctl enable --now wordcraft-autoupdate.timer
```

## Updates

Daily while on AC power, or right-click WordCraft > Update WordCraft, or `wordcraft-update`.
A release is installed only if it merges cleanly with the fixes and their tests pass. Saved
headers are backed up first. `wordcraft-update --rollback` returns to the previous version.
