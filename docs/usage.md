# Usage of vib

## Commands

Only `vib apply`, `vib edit`, `vib restore`, `vib setup`, `vib sync` and `vib uninstall` change files. All of
them except `vib edit` show all changes and ask first. `vib edit` starts the editor from the variable `VISUAL` or `EDITOR`, or `vi` if
you set neither.

| Command | Description |
|---|---|
| `vib render` | Print the shell code of all profiles in your config file |
| `vib render KIND NAME` | Print the shell code of one profile or expression set |
| `vib get KIND [NAME]...` | List resources of one kind, sorted by name |
| `vib get all` | List the resources of every kind in one namespace |
| `vib get all --all-namespaces` | List the resources of every kind in all repositories of your config file, with the column `NAMESPACE` |
| `vib describe KIND NAME` | Show the source and the profiles of a resource. For a file set or script set also show the state of each file, for example `vib describe fileset tmux` |
| `vib describe NAME` | Show every resource and every installed file with this name |
| `vib describe PATH` | Show the source and the state of an installed file, for example `vib describe ~/.local/bin/morning` |
| `vib grep PATTERN` | Search your resource files, scripts, config files and notes with a regular expression |
| `vib lint DIRECTORY` | Check the files of one repository, or of all repositories in a directory |
| `vib lsp` | Start the language server. Your editor runs this command |
| `vib setup` | Write the config file and install the shell code, scripts and files of your profiles. It makes no commit and uses no network |
| `vib sync` | Commit, merge and push your repositories, install the shell code, scripts and files of all profiles in your config file, and remove the ones that no profile uses anymore |
| `vib diff` | Fetch the commits of your other machines and show the changes of `vib sync`, but make no change |
| `vib apply -f FILE` | Save the resources of one YAML file in your repository and install their files. It makes no commit and uses no network |
| `vib restore COMMIT` | Bring back the content of an old commit as a new commit and install the files. The next `vib sync` sends the new commit |
| `vib restore COMMIT PATH...` | Bring back only some files or directories, for example `vib restore 519c663 scripts/common` |
| `vib edit NAME` | Open the YAML file of a resource or the source of an installed file in your editor and report invalid resources afterwards |
| `vib edit NAME FILE` | Open one file of a script set, file set or doc set, for example `vib edit common morning` |
| `vib edit PATH` | Open the source of an installed file, for example `vib edit ~/.tmux.conf` |
| `vib uninstall` | Remove the installed files, the vib block in your shell file, the config file and the program. Your repositories stay |

`vib describe` and `vib edit` read a text with a slash as a path from the current
directory. A text without a slash is the name of a resource or of an installed file. If a
resource and an installed file have the same name, `vib edit` opens the resource.

You can write `KIND` in upper or lower case. `vib render` accepts only `expressionset`
and `profile`.

| `KIND` | Content |
|---|---|
| `cronjob` | Scripts that cron starts at fixed times |
| `docset` | Your notes. vib never copies them to your home directory |
| `expressionset` | Aliases, functions and other shell code |
| `fileset` | Config files that vib installs in your home directory |
| `forgeworkspace` | Forge workspaces that vib clones when their directory is missing |
| `profile` | The sets that one type of machine uses |
| `repository` | Git repositories that vib clones when their directory is missing |
| `resolver` | A template that turns a name and a value into shell code |
| `scriptset` | Scripts that vib installs in `~/.local/bin` |

`vib get` prints a table by default. Use `--output` to get `json`, `yaml` or `name`
instead. If you give exactly one name, `json` and `yaml` print a single object.
Otherwise they print a list.

`vib render`, `vib get` and `vib grep` stop at a mistake in a resource file and print
nothing. With `--force` they leave out the broken part, print the rest, print the mistake
as an error and end with exit code 1. `vib render` without a name leaves out the
complete repository. The other commands leave out only the broken file.

## Config file

You can use several repositories at the same time, for example one of your own and one
of your team. List them in `~/.config/vib/config.yaml`:

```yaml
defaultNamespace: private
repositories:
  - namespace: team-a
    address: git@github.com:team/setup.git
    profile: linux
  - namespace: private
    address: git@github.com:you/your-setup.git
    profile: linux
```

| Key | Description |
|---|---|
| `defaultNamespace` | Namespace to use if you do not set `--namespace` |
| `insecureSkipSignatureVerify` | vib signs your commits and refuses commits of other machines without the SSH signature of a key in `~/.config/vib/allowed_signers`. The value `true` switches both off. vib then installs scripts of everybody who can push to your repository. The default is `false` |
| `repositories` | The repositories that vib reads. vib ignores all other directories |
| `namespace` | Name of the directory in `~/.local/share/vib` that contains the repository. Use at least two lowercase letters and digits, with single dashes between words, for example `team-a` |
| `address` | Address of the Git repository. `vib sync` fetches from this address and pushes to it, and ignores the remotes of git. Leave the key out for a repository that exists only on this machine |
| `profile` | Name of the profile to use from this repository |

`vib setup` changes this file for you. In a terminal, the command opens a screen that shows
the repository, the profile and the shell file of this machine and explains each mistake.
Nothing changes before you press `y` below the list of changes. A flag of the command fills
its value into the screen.

With `--force`, or without a terminal, the command opens no screen and reads only the flags
and the config file:

| Goal | Command |
|---|---|
| Add a repository | `vib setup --namespace=team-a --repository=git@github.com:team/setup.git --profile=linux` |
| Add a repository that exists only on this computer, or remove its address | `vib setup --namespace=notes --local-only --profile=laptop` |
| Use another profile | `vib setup --profile=wsl` |
| Use another profile of another repository | `vib setup --namespace=team-a --profile=wsl` |
| Change the address, or add one to a repository without an address | `vib setup --repository=git@github.com:you/your-setup.git` |
| Switch the signatures of commits off | `vib setup --insecure-skip-signature-verify` |
| Switch the signatures of commits on again | `vib setup --insecure-skip-signature-verify=false` |

`vib setup` does not clone a repository yet. Clone it into `~/.local/share/vib`, or create
a symbolic link there. The first repository becomes the `defaultNamespace`. The command
changes only single values or adds lines at the end of the list, so your comments stay.

vib refuses an address such as `https://TOKEN@github.com/you/setup.git`, because other
programs can read the config file. Use an SSH address, or let the credential helper of
git store the token. `vib lint ~/.config/vib` and your editor find such an address in an
existing config file.

`vib render` prints the profiles in the order of the list. If two profiles define the
same alias, the shell uses the last one. In this example, your own aliases override the
aliases of your team.

`vib lint` and your editor show an error at the exact line for each of these mistakes:

- a profile lists a set that does not exist
- an expression set uses a resolver that does not exist
- two profiles, two resolvers or two sets of a repository have the same name
- a script has no file or no description, or a file in `scripts/NAME` has no entry
- a file set has no files in `files/NAME`
- `bash -n` reports a mistake in a function or in an entry of the resolver `plain`
- an alias has the name of a bash keyword such as `if`
- an alias or a function has the name `alias`

`vib lint` and your editor show an info for each alias, function and variable that the
profile of a later repository defines again. The info does not change the exit code:

```text
/home/ada/.local/share/vib/team-a/resources/git.yaml:12:7: info: alias "k" is defined again in private/resources/kubectl.yaml:9 by the profile linux of namespace private, the last definition wins
```

An earlier value of a variable can still be in use. For example, `PATH: $HOME/go/bin:$PATH`
adds a directory to the value of the earlier profile.

vib compares only the profiles in your config file. If a repository is missing or
contains an error, vib leaves it out of the comparison.

## Namespaces

A namespace is a Git repository in `~/.local/share/vib`. Its YAML files are in the
`resources` directory of the repository. `get`, `grep` and `render KIND NAME` work on
one namespace, which is the first of these values that you set:

1. the flag `--namespace`
2. the environment variable `VIB_NAMESPACE`
3. `defaultNamespace` in the config file

`vib render --namespace=team-a` prints only the profile of this repository.

`vib sync` and `vib diff` work on all repositories in your config file.
`vib sync --namespace=team-a` installs and removes only the files of `team-a`, and prints
`sync only team-a` first. `VIB_NAMESPACE` does the same. `defaultNamespace` never limits a
sync. `env -u VIB_NAMESPACE vib sync` ignores the variable.

A sync of one repository follows these rules:

- vib still reads all repositories, so an error in another repository stops the sync.
  `--force` goes on without the repository that has the error.
- vib stops if you removed a repository from the config file while its files are still
  installed. With `--force` these files stay, vib prints an error for each of them and
  ends with exit code 1. Add the repository again, or delete the files.
- vib changes your shell file only if you sync the repository of `defaultNamespace`.
- vib stops if a file of `team-a` would overwrite a file that another repository installed.
  The usual reason is a file that you moved from one repository to another. Run
  `vib sync` without a namespace to move the installed file. `--force` keeps the installed
  file, syncs everything else and ends with exit code 1.

`vib apply` and `vib restore` change one repository. They use `--namespace` and then
`defaultNamespace`.

A repository can only use its own resources and the built-in resolvers. If a
profile refers to an expression set from another namespace, `vib lint` reports an
error, and the other commands stop. To fix it, copy the expression set into your
repository and remove `namespace` from the reference.

## Notes

A `DocSet` is a directory of notes. vib reads the notes and never copies them to your
home directory, so a profile cannot list a `DocSet`. Write this resource and put your
notes into `docs/notes`:

```yaml
apiVersion: vib.amahdha.com/v1alpha1
kind: DocSet
metadata:
  name: notes
```

`vib edit notes todo.md` opens the note `docs/notes/todo.md` in your editor, and
`vib grep` finds its lines.

## Apply a YAML file

`vib apply -f common.yaml` saves each resource of the file in the directory `resources` of
your repository. If the profile of this machine uses the script set or file set, vib also
installs its files. `vib apply -f - --force` reads the YAML text from the standard input.

- A new resource gets its own file, for example `resources/scriptset.common.yaml`.
- An existing resource stays in its file. vib stops if this file contains other resources
  too, because it replaces the complete file.
- vib removes no installed file and does not change your shell file. `vib sync` does both.
- A file that another repository installed stays as it is. Without `--force` vib stops and
  changes nothing. With `--force` it installs the other files and ends with exit code 1.

## Go back to an old commit

`vib restore 519c663` brings back the content of the commit `519c663`. The history stays,
because vib saves the old content as a new commit on top. The new commit has the message
`Restore 519c663`. Your other machines get it with the next `vib sync`.

- `git log --oneline` in your repository shows the commits. Every name that git knows works,
  for example `main~2`.
- vib first commits your present changes with the message `Local changes`, so nothing gets
  lost.
- vib refuses a commit that was never part of your branch.
- vib searches your present changes and the old content for passwords and keys, and stops
  before the commit if it finds one.
- Notes come back too. Use `vib restore 519c663 scripts files resources` to keep your
  present notes.
- vib never runs git in a repository without an `address`, so `vib restore` stops there.

## Installed files

| Key | Kind | Description |
|---|---|---|
| `push` | `Profile` | Set it to `true` and `vib sync` pushes your commits to the `address` of the repository. Set it to `false` and your commits stay on this machine |
| `shellFile` | `Profile` | File in your home directory that loads your profiles in every new shell. vib uses the value from the profile of `defaultNamespace` |
| `comment` | `ScriptSet` and `FileSet` | Start of a comment line, for example `#`. vib adds a comment with the path of the source to each installed file. Use `none` for files without comments, for example JSON |
| `replacesSystemCommand` | Script in a `ScriptSet` | Set it to `true` to install a script with the name of a system command such as `ls` |
| `writable` | `FileSet` | Set it to `true` if a program changes the files itself |

vib does not install a file that git ignores or a directory `.git`. If a file set contains
another git repository, vib installs only its files that your own repository tracks. The
list shows each of these cases.

If a repository with a mistake installed `~/.zshrc`, another repository cannot use this file
as `shellFile` before the repair, also with `--force`. The same rule counts for a file
that must become a directory, and for a directory that must become a file.

`vib setup` installs the files that you see in your repository. `vib sync` installs the
content that git stores. The two differ if `.gitattributes` changes the content, for example
with `eol=crlf`. `vib sync` refuses files of Git LFS, because it cannot search their content
for passwords and keys.

If you move a file from one repository to another and the new repository has a mistake,
`vib sync --force` removes the installed file. The next `vib sync` after the repair installs
the file again.

vib stores a list of its installed files in `~/.local/state/vib`. `vib sync` never overwrites
or deletes any other file.

`vib sync` also installs the shell code of your expression sets:

| File | Content |
|---|---|
| `~/.local/state/vib/shell/NAMESPACE.sh` | The aliases, functions and variables of one repository |
| `~/.local/state/vib/shell.sh` | Loads the files of all repositories in the order of `repositories` |

A new shell loads only these files and does not start vib, so a new alias works after
`vib sync`. Before `vib sync` changes a file, `bash -n` checks the syntax of the shell code.
If one entry contains a mistake, all files stay as they are, and new shells still work.
With `--force`, only the shell code of the repository with the mistake stays as it is.

A function can use an extended pattern such as `!(a)` only after the command
`shopt -s extglob`. Add this command as an entry of the resolver `plain` to an earlier set
of the same profile. `vib lint` and `vib sync` report a pattern without this command.

If you open an installed file with this comment, your editor shows a warning with the
command that opens the source, for example `vib edit common morning`.

If you edited an installed file, `vib sync` stops and changes nothing. The error shows a
command that moves your file away. Run it, copy your edit to the source and run `vib sync`
again. `vib sync --force` overwrites the edited file and prints the lost lines completely,
also a line with a password.

If you edited the vib block in your shell file, `vib sync` prints an error for each
edited line and shows which lines get lost. Answer `n` to change nothing, and move your
lines outside of the block. `vib sync --force` overwrites the block without a question
and prints the lost lines.

## Cron jobs

The program cron starts commands at fixed times. Your cron table is the list of these
commands. A `CronJob` adds one script to this table. This example starts the script
`backup-notes` each night at 3:

```yaml
apiVersion: vib.amahdha.com/v1alpha1
kind: CronJob
metadata:
  name: backup-notes
spec:
  schedule: "0 3 * * *"
  script: backup-notes
```

Add the name of the cron job to `refs` in your profile. A script set of the same profile must
contain the script.

`schedule` has five fields: minute, hour, day, month and weekday. You can also write
`@hourly`, `@daily`, `@weekly`, `@monthly`, `@yearly` or `@reboot`.

`vib setup`, `vib sync` and `vib restore` write two lines for each cron job and keep every
other line of the table:

```text
# Managed by vib. CronJob: private/backup-notes. Written line: 0 3 * * * $HOME/.local/bin/backup-notes
0 3 * * * $HOME/.local/bin/backup-notes
```

- If no profile uses the cron job anymore, `vib sync` removes its two lines.
- If you edited the second line with `crontab -e`, `vib sync` stops and shows the edited line.
  Copy your change to the resource file. `vib sync --force` overwrites the edited line.
- If you remove a repository from your config file, its cron jobs stay in the table. Remove
  them with `crontab -e`.
- cron uses a short `PATH`. A script that cron starts finds your other scripts only with
  their path, for example `$HOME/.local/bin/morning`.

## Cloned repositories

A `Repository` is a Git repository that vib clones into your home directory, for example a
plugin of another program:

```yaml
apiVersion: vib.amahdha.com/v1alpha1
kind: Repository
metadata:
  name: tmux-plugin-manager
spec:
  address: https://github.com/tmux-plugins/tpm
  path: .tmux/plugins/tpm
```

Add the name of the repository to `refs` in your profile. `path` starts in your home
directory.

- If `path` is missing, `vib sync` clones the repository.
- If the server has new commits, `vib sync` shows their number, asks, and moves your clone
  to the newest commit with `git merge --ff-only`.
- vib changes nothing in your clone when it has local changes or own commits, when it is not
  on the default branch of the server, when it is not a clone of `address`, or when the new
  commits would overwrite a file that git ignores. `vib sync` prints the reason. vib never
  deletes a cloned repository.
- vib never changes a submodule, which is a second repository inside of your clone. If you
  use submodules, `vib sync` prints the command that updates them.
- `vib diff` fetches too and shows the same list. `vib describe repository NAME` uses no
  network and shows the state after the last fetch, for example
  `cloned, 3 commits behind, run vib sync`.
- If the server does not answer within 10 seconds, `vib sync` makes all other changes, prints
  the name of the repository and ends with exit code 1. Run `vib sync` again later. The
  download of the commits after this answer has no time limit.
- vib does not check the signatures of a cloned repository, because vib installs nothing
  from it. An update can bring new code of other people, so look at the address before you
  say yes.

## Forge workspaces

A forge workspace is a directory with several repositories that the build tool forge creates
from one repository. A `ForgeWorkspace` has the same keys as a `Repository`:

```yaml
apiVersion: vib.amahdha.com/v1alpha1
kind: ForgeWorkspace
metadata:
  name: team-tools
spec:
  address: git@github.com:you/team-tools-factory.git
  path: workspaces/team-tools
```

If nothing exists at `path`, `vib sync` runs `forge clone` after all other changes. The rules
of a cloned repository also apply to a forge workspace. On a machine without forge, `vib sync` makes
all other changes and ends with exit code 1.

forge can stop before its end, for example when the network fails. The directory then exists,
so vib does not start forge again. Run the command that `vib sync` printed before the start.

## Uninstall

`vib uninstall` shows a list and asks before it removes these files and entries:

- the vib block in `~/.bash_profile`, `~/.bashrc`, `~/.zshrc` and the `shellFile` of your profile
- the cron jobs of the repositories in your config file
- every file that vib installed
- `~/.config/vib/config.yaml` and `~/.config/vib/allowed_signers`
- the program `~/.local/bin/vib`
- `~/.local/state/vib`, unless it contains a file that vib did not write

Your repositories in `~/.local/share/vib` stay. The cloned repositories and the forge
workspaces stay too. `vib uninstall` makes no commit and uses no network. An open shell keeps its
aliases until you close it.

`vib uninstall` also removes a file that you had before vib, if the file had the same content
as the file in your repository when vib installed it. The copy in your repository stays.

`vib uninstall` removes `~/.local/bin/vib` even if you start vib from another directory. The
program in the other directory stays.

`vib uninstall --namespace=NAME` works only if your config file has no other repository,
because `vib uninstall` removes the files of all repositories.

If you edited an installed file, `vib uninstall` stops and changes nothing, in the same way
as `vib sync`. `vib uninstall --force` removes the edited file and prints its lines.

If a repository is no longer in your config file and its files are still installed, vib
stops and prints the name of the repository and the files. With `--force`, these files stay.

If your computer stops in the middle of `vib uninstall`, the next command that changes
files undoes or completes the changes first. If the program is already gone, download vib
again and start `vib uninstall`.

## Resolvers

A resolver is a template that turns a name and a value into shell code. vib has
five built-in resolvers in the namespace `vib-system`.

| Resolver | Shell code |
|---|---|
| `alias` | `alias NAME='VALUE'` |
| `environment` | `NAME="VALUE"` |
| `environment-exported` | `NAME="VALUE"` and `export NAME` |
| `function` | A function with the value as its body |
| `plain` | The name only |

You can also write your own resolver. Its template needs one placeholder for each
entry in `fmtArguments`.

| Placeholder | Output |
|---|---|
| `%s` | The value, unchanged |
| `%q` | The value in double quotes. The shell still expands `$HOME` and `$(date)` |
| `%l` | The value in single quotes. The shell expands nothing |
| `%%` | A percent sign |

## Limitations

vib does not support `case`, `<<`, `$'` or backticks inside `$( )`. Move such a
command into a function and call the function inside `$( )`.

`vib lint` uses `bash -n` only for functions and for entries of the resolver `plain`. It
does not check the shell code that your own resolver creates.

If the directory of a repository in `~/.local/share/vib` is a symbolic link, use the
path in `~/.local/share/vib` to open its files and to run `vib lint`. If you use the path
of the linked directory, you do not see the info about a name that is defined again.

## Development

Most files in `src` are generated. These are the files that you edit:

| File | Content |
|---|---|
| `api/resource.v1alpha1.yaml` | Schema of the resource files |
| `controllers.yaml` | Settings, types, controllers and error messages |
| `src/controller/resource_controller.rs` | `render`, `get`, `grep` and `edit` |
| `src/controller/validation_controller.rs` | `lint` and the errors in the editor |
| `src/controller/machine_controller.rs` | `setup`, `sync`, `diff`, `describe`, `apply`, `restore` and `uninstall` |
| `src/controller/setup_controller.rs` | Screen of `vib setup` |
| `src/util/bash_mistakes.rs` | Command that finds invalid shell code with `bash -n` |
| `src/util/config_text.rs` | Changes of the config file that keep all comments |
| `src/util/generated_shell_code.rs` | Path and content of the shell code that new shells load |
| `src/util/git_settings.rs` | Settings of git that a signature needs |
| `src/util/installed_file.rs` | Path, mode and comment of an installed file |
| `src/util/shell_block.rs` | The vib block in the shell file |
| `src/util/written_resource.rs` | Kind and name of each resource in a file, also if the file is invalid |
| `src/util/resource_mistakes.rs` | Checks that a schema cannot express |
| `src/util/shell_text.rs` | Shell quoting and resolver templates |
| `src/util/wrapped_text.rs` | Line breaks for long texts on the screen |
| `src/driver/cli/cli.yaml` | Commands |
| `src/driver/lsp/lsp.yaml` | File patterns of the language server |
| `src/driver/tui/tui.yaml` | Keys of the screen |
| `e2e/cases.yaml` | End-to-end tests |

Run `forge build` after you change a YAML file.
