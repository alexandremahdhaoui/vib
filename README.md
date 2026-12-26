# vib

vib manages your shell aliases, functions and environment variables as YAML files
in a Git repository, so that all your machines share the same setup.

vib is being rewritten in Rust and does not change files yet. You write the YAML
files yourself, and vib checks them and prints the shell code. The old version in
Go is still available as release `v1.0.0`, but it uses a different directory
layout.

## Commands

| Command | Status | Description |
|---|---|---|
| `render` | available | Print the shell code of your profiles, or of one resource |
| `get` | available | List resources as a table, names, JSON or YAML |
| `grep` | available | Search your files with a regular expression |
| `lint` | available | Check your files for errors |
| `lsp` | available | Show the same errors in your editor |
| `apply` | planned | Save a resource and install its files |
| `sync` | planned | Commit, pull and push your repository, then update the machine |
| `edit` | planned | Open a resource in your editor and check it afterwards |
| `diff` | planned | Show what `sync` would change |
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

`NAME` is the name of the set. Today, `vib lint` and your editor check script sets
and file sets. A later version of vib will install their files.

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

## Documentation

- [Usage guide](./docs/usage.md) for commands, namespaces and resolvers
- [Example files](./examples/README.md)
- [Schema](./api/resource.v1alpha1.yaml) of the resource files

The test `tests/readme_in_bash.rs` runs all commands of this README and compares
their output.
