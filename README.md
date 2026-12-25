# vib

vib keeps your aliases, functions and variables in YAML files and prints them as
shell text. The files stand in one git repository, so each of your machines can
load the same shell.

**vib is a new program in Rust, and vib cannot change a file yet.** You write the
YAML files yourself, and vib reads, checks and prints them. The release `v1.0.0`
holds the old program in Go, which stores its files in other directories.

## Commands

| Command | State | Effect |
|---|---|---|
| `render` | works | prints the shell text of a profile or of one set |
| `get` | works | prints the resources of one kind as a table, as names, as JSON or as YAML |
| `grep` | works | prints each line of your files that fits a regular expression |
| `lint` | works | checks your files and prints the file, line and column of each mistake it finds |
| `lsp` | works | shows the same mistakes inside an editor |
| `apply` | missing | will store a resource and place its files |
| `sync` | missing | will commit, fetch and push your repository and update the machine |
| `edit` | missing | will open the source of a resource and check the file afterwards |
| `diff` | missing | will show what a sync would change |
| `setup` | missing | will install vib on a machine and check the config in a terminal screen |

## Get the program

**No release and no installer of the Rust program exist yet.** You must build vib
yourself, and a clone of this repository alone does not build. The versions of all
crates stand in the repository
[devtools-factory](https://github.com/alexandremahdhaoui/devtools-factory), and
the tool [forge](https://github.com/alexandremahdhaoui/forge) creates the
workspace from it. The examples below need the finished program `vib` in your
`PATH`.

## Try the examples

The directory [`examples`](./examples/README.md) holds six resource files. Run
these commands in the directory of this README.

```sh
vib lint examples
vib get expressionset --namespace=example --resources-dir=examples/resources
```

```text
NAME              KIND
alias             ExpressionSet
env               ExpressionSet
git               ExpressionSet
kubectl           ExpressionSet
kubectl-aliases   ExpressionSet
```

`vib lint` prints nothing when the files hold no mistake.

```sh
vib grep 'git (push|pull)' --namespace=example --resources-dir=examples/resources
```

```text
git.yaml:34:    - gp: git pull
git.yaml:35:    - gP: git push
```

## Write your own files

vib reads three kinds of resources.

| Kind | Content |
|---|---|
| `ExpressionSet` | a list of names with their values, for example aliases |
| `Profile` | the sets that one type of machine loads |
| `Resolver` | a template that turns a name and a value into shell text |

Your repository stands in `~/.local/share/vib` below a name that you choose. The
name is the namespace. This example uses the namespace `private` and writes one
set and one profile.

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
vib render profile laptop --namespace=private
```

```text
alias gs='git status'
alias gd='git diff'
```

The config file saves you the flag `--namespace`.

```sh
mkdir -p ~/.config/vib
echo 'namespace: private' > ~/.config/vib/config.yaml
vib render profile laptop
```

```text
alias gs='git status'
alias gd='git diff'
```

Add this line to `~/.bashrc` or `~/.zshrc`. Each new shell then loads the
profile `laptop`.

```sh
eval "$(vib render profile laptop)"
```

## More

- [Usage guide](./docs/usage.md) explains the resolvers, the namespaces and the
  files of this crate.
- [Examples](./examples/README.md) lists the example files.
- [Schema](./api/resource.v1alpha1.yaml) describes each key of a resource file.

The test `tests/readme_in_bash.rs` runs each command block of this README and
compares the output.
