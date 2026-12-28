# Rustine

**English** | [Français](README.fr.md)

[![version](https://img.shields.io/github/v/release/Antidote1911/rustine?label=version&color=35a8c8)](https://github.com/Antidote1911/rustine/releases/latest)
[![downloads](https://img.shields.io/github/downloads/Antidote1911/rustine/total?label=downloads&color=ff509e)](https://github.com/Antidote1911/rustine/releases)
[![Build](https://github.com/Antidote1911/rustine/actions/workflows/build.yml/badge.svg?branch=main)](https://github.com/Antidote1911/rustine/actions/workflows/build.yml)
![platforms](https://img.shields.io/badge/platforms-Windows%20%7C%20Linux-6f5bd6)
[![license](https://img.shields.io/badge/license-GPL%20v3-blue)](LICENSE)

**Turn your changes to a game or a program into one small file that anyone can run.**

You made a translation, a mod or a fix? With Rustine, you build a *patch*: a small program with its own window, which
puts your changes in the right place on other people's computers. They have nothing to install: they open it and click a button.

![The Rustine studio: the steps of the patch on the left, its window in the center, ready-made looks on the right](docs/images/studio.png)

## What you can do

- **Change files**: a line in a settings file, or data inside a program.
- **Add files**: one file, or a whole folder of mods.
- **Reach Windows and Linux** from the same project.
- **Give your patch a style**: nine ready-made looks, your own pictures, colors, animated effects and music.
- **Try without risk**: a simulation shows what would change, without writing anything.
- **Go back**: the patch backs up files before changing them, and its *Restore* button puts them back. The Windows registry is the exception: it is not restored.

The studio is in English and French. You do not need to know how to program.

## Download

Get the latest version from the **[download page](https://github.com/Antidote1911/rustine/releases/latest)**:

| Your computer | File to choose |
|---|---|
| **Windows 10 or 11** | the one ending in `-setup.exe`, then follow the installer |
| **Windows, without installing** | the one ending in `-portable.zip`: unzip it, then open `rustine.exe` |
| **Linux** | the one ending in `.AppImage`: allow it to run in the file's properties, then open it |

Rustine is not signed, so Windows may show a warning the first time. Only download it from the page above.

## Your first patch

1. **Pick a look** on the welcome screen, and click the texts to write your own.
2. **Add the steps** with *Add*, on the left: find the game's folder, change a file, add a folder...
3. **Read the Checks panel**: it tells you what is missing.
4. **Simulate** on a copy of the game, with *Project > Simulate on a folder*.
5. **Click Create Patch**, and share the file you get.

The manual explains every step, with fifteen complete examples. Open it in the studio: *Info > Manual*.

## Need help?

Something does not work, or you have an idea? [Open an issue](https://github.com/Antidote1911/rustine/issues).

Only share changes you have the right to share, and never the game itself.

## To go further

**[Technical documentation](TECHNICAL.md)**: every module, patch protection, command line, building from source.

Rustine is free software, under the [GPL v3](LICENSE) license. It also uses [other people's work](THIRD-PARTY.md).
