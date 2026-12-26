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
| `get` | available | List resources as a table, names, JSON or YAML |
| `grep` | available | Search your files with a regular expression |
| `lint` | available | Check your files for errors |
| `lsp` | available | Show the same errors in your editor |
| `sync` | available | Install the scripts and files of your profiles. Commit, pull and push are planned |
| `diff` | available | Show the changes of `sync` and change nothing |
| `apply` | planned | Save a resource and install its files |
| `edit` | planned | Open a resource in your editor and check it afterwards |
| `setup` | planned | Set up vib on a new machine |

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

There are five kinds of resources.

| Kind | Description |
|---|---|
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
ignores a repository that is not in this list.

```sh
mkdir -p ~/.config/vib
cat > ~/.config/vib/config.yaml <<'EOF'
defaultNamespace: private
repositories:
  - namespace: private
    address: git@github.com:you/your-setup.git
    profile: laptop
EOF
vib render
```

```text
alias gs='git status'
alias gd='git diff'
```

Add this line to `~/.bashrc` or `~/.zshrc` to load your profiles in every new shell.

```sh
eval "$(vib render)"
```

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
cat >> ~/.local/share/vib/private/resources/laptop.yaml <<'EOF'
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
- vib deletes an installed file when the file is no longer in your profile.
- If a change fails, vib undoes all changes before it.

## Documentation

- [Usage guide](./docs/usage.md) for commands, namespaces and resolvers
- [Example files](./examples/README.md)
- [Schema](./api/resource.v1alpha1.yaml) of the resource files

The test `tests/readme_in_bash.rs` runs all commands of this README and compares
their output.
