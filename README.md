# vib

vib manages your shell aliases, functions, environment variables, scripts and
config files in a Git repository, so that all your machines share the same setup.

vib is being rewritten in Rust. You write the YAML files yourself. vib checks them,
prints the shell code and installs your scripts and files. vib does not run Git
yet, so you commit and push your repository yourself. The old version in Go is
still available as release `v1.0.0`, but it uses a different directory layout.

## Commands

| Command | Status | Description |
|---|---|---|
| `render` | available | Print the shell code of your profiles, or of one resource |
| `get` | available | List resources of one kind or of all kinds as a table, names, JSON or YAML |
| `describe` | available | Show the source, the profile and the state of an installed file, or the source of a resource |
| `grep` | available | Search your resource files, scripts, config files and notes with a regular expression |
| `lint` | available | Check your files for errors |
| `lsp` | available | Show the same errors in your editor |
| `sync` | available | Install the scripts and files of your profiles and load them in your shell. Commit, pull and push are planned |
| `diff` | available | Show the changes of `sync` and change nothing |
| `edit` | available | Open a resource or one of its files in your editor and report invalid resources afterwards |
| `setup` | available | Choose the repository and the profile of this machine and install everything. A terminal screen is planned |
| `apply` | planned | Save a resource and install its files |

## Installation

There is no release of the Rust version yet, so you have to build vib from
source. A clone of this repository is not enough, because the versions of all
dependencies are in another repository. The README of
[devtools-factory](https://github.com/alexandremahdhaoui/devtools-factory#create-the-workspace)
shows the commands that install the tools, clone the workspace and build vib.

The build writes the program to `target/release/vib` in the root directory of the
workspace. The commands below expect `vib` in your `PATH`.

## Examples

The [`examples`](./examples/README.md) directory contains six resource files. Run
these commands in the root directory of this repository.

```sh
vib lint examples
vib get expressionset --config-file=examples/config.yaml --data-dir=.
```

```text
NAME              KIND
alias             ExpressionSet
env               ExpressionSet
git               ExpressionSet
kubectl           ExpressionSet
kubectl-aliases   ExpressionSet
```

`vib lint` prints nothing if all files are valid.

```sh
vib grep 'git (push|pull)' --config-file=examples/config.yaml --data-dir=.
```

```text
examples/resources/git.yaml:34:    - gp: git pull
examples/resources/git.yaml:35:    - gP: git push
```

## Getting started

There are six kinds of resources.

| Kind | Description |
|---|---|
| `DocSet` | Your notes. The files are in `docs/NAME`, and vib never copies them |
| `ExpressionSet` | A list of names and values, for example aliases |
| `ScriptSet` | Scripts for `~/.local/bin`. The files are in `scripts/NAME` |
| `FileSet` | Files for your home directory. The files are in `files/NAME` |
| `Profile` | The sets for one type of machine |
| `Resolver` | A template that turns a name and a value into shell code |

`NAME` is the name of the set.

Your repository is a directory in `~/.local/share/vib`. The name of that directory
is called the namespace. The following example creates an expression set and a
profile in the namespace `private`.

```sh
mkdir -p ~/.local/share/vib/private/resources
cat > ~/.local/share/vib/private/resources/git.yaml <<'EOF'
apiVersion: vib.amahdha.com/v1alpha1
kind: ExpressionSet
metadata:
  name: git
spec:
  resolverRef:
    name: alias
    namespace: vib-system
  keyValues:
    - gs: git status
    - gd: git diff
EOF
cat > ~/.local/share/vib/private/resources/laptop.yaml <<'EOF'
apiVersion: vib.amahdha.com/v1alpha1
kind: Profile
metadata:
  name: laptop
spec:
  refs:
    - name: git
EOF
```

The config file lists your repositories and the profile to use from each one. vib
ignores a repository that is not in this list. `vib setup` writes this file. Without
`--force` the command asks before it changes anything.

```sh
vib setup --namespace=private --repository=git@github.com:you/your-setup.git --profile=laptop --force
```

```text
create /home/you/.config/vib/config.yaml
  + defaultNamespace: private
  + repositories:
  +   - namespace: private
  +     address: git@github.com:you/your-setup.git
  +     profile: laptop
create managed /home/you/.local/state/vib/shell/private.sh
  + # Managed by vib. Source: private/resources
  + alias gs='git status'
  + alias gd='git diff'
create managed /home/you/.local/state/vib/shell.sh
  + # Managed by vib. Source: ~/.config/vib/config.yaml
  + {
  +   if [ -r "$HOME/.local/state/vib/shell/private.sh" ]; then
  +     . "$HOME/.local/state/vib/shell/private.sh"
  +   fi
  + }
Done
```

vib writes your aliases, functions and variables as shell code into one file for each
repository. Run this command to load them in the current shell.

```sh
. ~/.local/state/vib/shell.sh
```

Add `shellFile` to your profile to load the same file in every new shell. `vib sync`
then adds a block of five lines to your shell file.

```sh
echo '  shellFile: .bashrc' >> ~/.local/share/vib/private/resources/laptop.yaml
vib sync --force
```

```text
create /home/you/.bashrc
  + # >>> vib >>> managed by vib, run "vib setup" to change this block
  + if [ -r "$HOME/.local/state/vib/shell.sh" ]; then
  +   . "$HOME/.local/state/vib/shell.sh"
  + fi
  + # <<< vib <<<
Done
```

Run `vib sync` after each change of an alias, a function or a variable. `vib diff` shows
the changes that new shells do not use yet. The variables `VIB_NAMESPACE`,
`VIB_CONFIG_FILE` and `VIB_DATA_DIR` change only the commands of vib and not the start of
a shell.

## Scripts and config files

A `ScriptSet` lists scripts, and a `FileSet` installs every file of its directory.
The following example adds the script `morning` and the file `~/.tmux.conf`.

```sh
cd ~/.local/share/vib/private
mkdir -p scripts/common files/tools
printf '#!/bin/sh\necho "Good morning"\n' > scripts/common/morning
echo 'set -g mouse on' > files/tools/.tmux.conf
cat > resources/scripts-and-files.yaml <<'EOF'
apiVersion: vib.amahdha.com/v1alpha1
kind: ScriptSet
metadata:
  name: common
spec:
  comment: "#"
  scripts:
    - name: morning
      description: Say hello
---
apiVersion: vib.amahdha.com/v1alpha1
kind: FileSet
metadata:
  name: tools
spec:
  comment: "#"
EOF
```

Add the names of both sets to `refs` in your profile.

```sh
cat > ~/.local/share/vib/private/resources/laptop.yaml <<'EOF'
apiVersion: vib.amahdha.com/v1alpha1
kind: Profile
metadata:
  name: laptop
spec:
  shellFile: .bashrc
  refs:
    - name: git
    - name: common
    - name: tools
EOF
vib sync --force
```

```text
create managed /home/you/.local/bin/morning
  + #!/bin/sh
  + # Managed by vib. Source: private/scripts/common/morning
  + echo "Good morning"
create managed /home/you/.tmux.conf
  + # Managed by vib. Source: private/files/tools/.tmux.conf
  + set -g mouse on
Done
```

`vib sync` shows all changes and asks before it changes anything. `--force` skips
the question. `vib diff` shows the same changes and never asks. The comment in each installed file contains the path of its source.
Edit the source and run `vib sync` again.

- The installed files are read-only. Set `writable: true` in a `FileSet` if a
  program changes the files itself.
- vib never overwrites or deletes a file that you created or edited yourself. The
  command stops and prints the path of the file.
- vib changes only its own block in your shell file. If you edited the block, vib
  shows the lines that get lost before it asks.
- vib does not install a script with the name of a system command such as `ls`. Add
  `replacesSystemCommand: true` to the script if you want to replace the command.
- vib deletes an installed file when the file is no longer in your profile. The
  list shows each deleted file and their number.
- vib deletes nothing if a repository, a profile or a set is missing or cannot be
  read. The command stops with an error.
- vib also stops if you remove a repository from the config file while its files are
  still installed. Delete these files first.
- If a change fails, vib undoes all changes before it.

## Claude Code

This repository contains a skill for Claude Code. With the skill, Claude finds your
scripts, edits the source instead of the installed copy and shows you `vib diff`
before anything changes. Run these two commands inside Claude Code:

1. `/plugin marketplace add alexandremahdhaoui/vib`
2. `/plugin install vib@vib`

## Documentation

- [Usage guide](./docs/usage.md) for commands, namespaces and resolvers
- [Example files](./examples/README.md)
- [Schema](./api/resource.v1alpha1.yaml) of the resource files

The test `tests/readme_in_bash.rs` runs all commands of this README and compares
their output.
