---
name: vib
description: This skill should be used when the user asks to "add an alias", "write a script", "change my shell setup", "edit my dotfiles" or "add a cron job", when a task needs a script or an alias of the user, and before any change of a file with the text "Managed by vib".
---

# vib

vib installs the aliases, scripts and files of the user from Git repositories in `~/.local/share/vib`.

1. Find a script before you write a new one: `vib get scriptset -o json` prints the scripts of one repository with their descriptions, and `vib grep PATTERN` searches its resource files, scripts, config files and notes.
2. Repeat both commands for each other `namespace` in `~/.config/vib/config.yaml`: `vib get scriptset -o json --namespace=NAMESPACE` and `vib grep PATTERN --namespace=NAMESPACE`.
3. Find the source of a file: `vib describe NAME` also accepts the path of an installed file and prints `Source`, a path below `~/.local/share/vib`.
4. Edit the source and never the installed copy. `vib sync` stops if the copy was edited.
5. Find mistakes: `vib lint ~/.local/share/vib` prints each error with its file and line. An info needs no repair.
6. Show the user the output of `vib diff`, which changes nothing.
7. Ask the user to run `vib sync`, which shows the changes again and asks before it installs them.

- A new script needs a file in `scripts/SET` and an entry with `name` and `description` in its `ScriptSet`.
- A function that runs `cd` or `export` in the current shell cannot become a script. Add it to an `ExpressionSet`.
- A Git repository that must exist in the home directory, for example a plugin, needs a `Repository` with `address` and `path`. `vib sync` also moves a clone without own changes to new commits of its server. A forge workspace needs a `ForgeWorkspace` with the same keys.
- vib installs a new set, `CronJob`, `ForgeWorkspace` or `Repository` only after you add its name to `refs` of the profile. A `DocSet` never goes into `refs`.
- A script that runs at fixed times needs a `CronJob` with `schedule` and `script`. Never edit the cron table. cron uses a short `PATH`, so such a script calls another script with `$HOME/.local/bin/NAME`.
