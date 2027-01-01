# vib

vib manages your shell aliases, functions, environment variables, scripts and
config files in a Git repository, so that all your machines share the same setup.

vib is being rewritten in Rust. You write the YAML files yourself. vib checks them,
prints the shell code, installs your scripts and files, and shares your changes with
your other machines. The old version in Go is still available as release `v1.0.0`,
but it uses a different directory layout.

## Commands

| Command | Status | Description |
|---|---|---|
| `render` | available | Print the shell code of your profiles, or of one resource |
| `get` | available | List resources of one kind or of all kinds as a table, names, JSON or YAML |
| `describe` | available | Show the source, the profile and the state of a resource or of an installed file |
| `grep` | available | Search your resource files, scripts, config files and notes with a regular expression |
| `lint` | available | Check your files for errors |
| `lsp` | available | Show the same errors in your editor |
| `sync` | available | Commit, merge and push your repositories, install the scripts and files of your profiles and load them in your shell |
| `diff` | available | Show the changes of `sync` and change nothing |
| `edit` | available | Open a resource, one of its files or the source of an installed file in your editor and report invalid resources afterwards |
| `setup` | available | Choose the repository and the profile of this machine and install everything, on a screen in the terminal or with flags |
| `apply` | available | Save the resources of one YAML file in your repository and install their files |
| `restore` | available | Bring back the content of an old commit as a new commit and install the files |
| `uninstall` | available | Remove vib and everything that vib installed on this machine, but keep your repositories |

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

There are nine kinds of resources.

| Kind | Description |
|---|---|
| `CronJob` | A script that cron starts at fixed times |
| `DocSet` | Your notes. The files are in `docs/NAME`, and vib never copies them |
| `ExpressionSet` | A list of names and values, for example aliases |
| `ScriptSet` | Scripts for `~/.local/bin`. The files are in `scripts/NAME` |
| `FileSet` | Files for your home directory. The files are in `files/NAME` |
| `ForgeWorkspace` | A workspace of the build tool forge that vib clones into your home directory |
| `Profile` | The sets for one type of machine |
| `Repository` | A Git repository that vib clones into your home directory and updates after a question |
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
  push: true
  refs:
    - name: git
EOF
```

With `push: true`, `vib sync` pushes your commits. vib signs these commits with your SSH
key and accepts only commits with the signature of a known key. The file
`~/.config/vib/allowed_signers` lists the known keys. These commands use the key
`~/.ssh/id_ed25519`. If you have no key, create one with `ssh-keygen -t ed25519` first.

```sh
git config --global gpg.format ssh
git config --global user.signingKey ~/.ssh/id_ed25519.pub
mkdir -p ~/.config/vib
echo "you@example.com $(cat ~/.ssh/id_ed25519.pub)" >> ~/.config/vib/allowed_signers
```

Create an empty repository on GitHub and turn the directory into a Git repository with a
signed first commit.

```sh
cd ~/.local/share/vib/private
git init --quiet --initial-branch=main
git add --all
git commit -S --quiet --message="First commit"
```

The config file lists your repositories and the profile to use from each one. vib
ignores a repository that is not in this list. `vib setup` writes this file. Without
`--force` the command asks before it changes anything.

```sh
vib setup --namespace=private --repository=git@github.com:you/your-setup.git --profile=laptop --force
```

```text
info: vib installs from private for the first time. The newest commit in the clone is HASH from DATE with the key KEY
info: compare this commit with another machine, because a signature does not prove that a commit is the newest one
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
commit private/resources/laptop.yaml
create /home/you/.bashrc
  + # >>> vib >>> managed by vib, run "vib setup" to change this block
  + if [ -r "$HOME/.local/state/vib/shell.sh" ]; then
  +   . "$HOME/.local/state/vib/shell.sh"
  + fi
  + # <<< vib <<<
push 2 commits of private, branch main to git@github.com:you/your-setup.git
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
  push: true
  shellFile: .bashrc
  refs:
    - name: git
    - name: common
    - name: tools
EOF
vib sync --force
```

```text
commit new file private/files/tools/.tmux.conf
commit private/resources/laptop.yaml
commit new file private/resources/scripts-and-files.yaml
commit new file private/scripts/common/morning
create managed /home/you/.local/bin/morning
  + #!/bin/sh
  + # Managed by vib. Source: private/scripts/common/morning
  + echo "Good morning"
create managed /home/you/.tmux.conf
  + # Managed by vib. Source: private/files/tools/.tmux.conf
  + set -g mouse on
push 1 commit of private, branch main to git@github.com:you/your-setup.git
Done
```

`vib sync` shows all changes and asks before it changes anything. `--force` skips
the question. `vib diff` shows the same changes and never asks. The comment in each
installed file contains the path of its source. Edit the source and run `vib sync` again.

- The installed files are read-only. Set `writable: true` in a `FileSet` if a
  program changes the files itself.
- If you edited an installed file, vib stops before it changes anything. The error shows a
  command that moves your file away. `vib sync --force` overwrites the file and prints
  the lost lines.
- vib never overwrites or deletes a file that you created yourself, also with `--force`.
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

## Several machines

Clone your repository into `~/.local/share/vib` on each machine and run `vib setup`
there. After that, `vib sync` does these steps for each repository with an `address`:

1. It commits your changes with the message `Local changes`.
2. It fetches the commits of your other machines and merges them.
3. It shows all changes and asks.
4. It installs the files and pushes your commits last.

- vib uses the branch that is checked out, and the branch with the same name on the server.
- The list shows the address that git really pushes to, also when a setting of git replaces
  the address in your config. An `https` address appears without its path, because the path
  can contain a token. vib stops when git fetches from one address and pushes to another
  one, because the commits of one server say nothing about the other server.
- If two machines changed the same line, vib changes nothing and prints the file. Merge
  with git and run `vib sync` again.
- If somebody rewrote the history on the server, for example to remove a password, vib
  stops and does not push the removed commits again. The message shows the newest commit on
  the server. Ask the owner of the repository before you clone it again. vib cannot notice
  the removal if you ran `git fetch` after it and before `vib sync`.
- Without a network, vib commits and installs your local state. It prints an error, ends
  with exit code 1 and pushes at the next `vib sync`.
- vib does not install a file or a script that git ignores, for example the swap file of
  an editor. The list names each of these files.
- If you edit a source file while vib waits for your answer, the edit waits for the next
  `vib sync`.
- vib never runs git in a repository without an `address`.
- To go back to an older state, run `vib restore COMMIT` and then `vib sync`. The history
  stays, because vib saves the old content as a new commit.

vib checks all repositories before it changes anything. A mistake in one of them, for
example a typing mistake that a colleague pushed, stops the command. The error shows the
repository, the file and the line. `vib sync --force` syncs the other repositories
completely. The broken repository keeps its files, its commits, its installed files and its
shell code. vib prints the mistake again and ends with exit code 1. If another repository
takes over a file of the broken one, the installed file stays as it is. `--force` never
pushes to a server with a rewritten history. It also never pushes a commit without a
signature, unless `insecureSkipSignatureVerify` is `true`.

## Passwords and keys

`vib sync` searches every commit for passwords and keys before it commits and before it
pushes. vib searches the content and the names of the files, the message and the author of
each commit, and the name of a new branch. The search uses the rules of
[betterleaks](https://github.com/betterleaks/betterleaks), which is part of vib. If vib finds
a possible secret, it changes nothing and prints the commit, the file, the line and the rule.
vib prints `***` instead of the secret. `--force` does not switch the search off.

If you edited an installed file, `vib diff` and `vib sync --force` print its lost lines
completely, also a line with a password.

- Move the secret to a file outside of the repository, or list the file in `.gitignore`.
- If the text is no secret, add the comment `betterleaks:allow` to the line.
- A file without comments, for example a JSON file, needs the SHA-256 hash of the text on
  its own line in `.betterleaksignore`. This command prints the hash:
  `printf %s 'TEXT' | sha256sum`
- vib cannot search a binary file or a file larger than 64 MB, and stops there too. If the
  file contains no secret, add its exact path to the file `.gitattributes` in the top
  directory of your repository, for example `/images/cat.png binary`. The error prints this
  line. git then shows no changed lines for this file. A pattern such as `*.png binary`
  does not count.
- vib never commits or pushes a file that ends with `.jks`, `.kdbx`, `.keystore`, `.p12` or
  `.pfx`, because these files contain keys. It also refuses files of Git LFS, because their
  content is not part of the commit.
- vib searches the commits and not what your own git hook `pre-push` does.
- If an old commit that is not on the server contains a secret, a new commit does not help,
  because a push sends every commit. Take the secret out of the old commit first.

## Signed commits

vib signs your commits. `vib setup`, `vib sync`, `vib apply` and `vib restore` install
nothing before every commit of the repository has the SSH signature of a key in
`~/.config/vib/allowed_signers`. It does not matter how a commit came into your clone, so
vib also checks commits after a new `git clone` or a `git pull`.
[Getting started](#getting-started) shows the commands that add your key. A repository
without an `address` needs no signatures, and vib installs your edits without a commit as
before.

- Add the public key of each of your machines to `~/.config/vib/allowed_signers` on all
  your machines. To share the keys between your machines, put the file into a file set as
  `files/NAME/.config/vib/allowed_signers`, and vib installs a copy. vib refuses a symbolic
  link into a repository, because everybody who can push there could then add a key.
- `vib setup --insecure-skip-signature-verify` switches the signatures off. vib then
  installs scripts of everybody who can push to your repository.
- vib refuses a commit without a known signature, for example an old commit or a commit
  that you made by hand. The message shows one git command that prints the changes and one
  that trusts them. Read the changes first, because a commit can install programs on your
  machine. The first command prints `?` for each byte that is no printable ASCII character,
  so no commit can hide a text from you. The letter `ü` appears as `??`. `git show HASH`
  prints the text with its accents, but use it only after you read the output of the first
  command, because `git show` can hide a text.
- The second command makes an empty signed commit with the message `Trust HASH`. You then
  trust the commit `HASH` and every commit below it. If the refused commit is only on the
  server, the message shows `git merge` first.
- vib installs nothing while a `git merge`, a `git rebase` or a similar command is not
  finished, because your directory can then contain files of a commit without a signature.
- A signature proves who made a commit. It does not prove that the commit is the newest one
  or that it was made for this branch or this repository. When vib installs from a repository
  for the first time on a machine, it prints the newest commit. Compare its hash with another
  machine. If `vib sync` gets newer commits from the server at that moment, vib prints the
  hash of the newest one without its date and its key. The first time means that none of the
  files of this repository exists in your home directory yet.
- If you copy the files of another person into your repository by hand, vib signs them as
  your own changes.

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
