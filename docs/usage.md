# Usage of vib

## Commands

Only `vib setup`, `vib sync` and `vib edit` change files. `vib setup` and `vib sync` show
all changes and ask first. `vib edit` starts the editor from the variable `VISUAL` or `EDITOR`, or `vi` if
you set neither.

| Command | Description |
|---|---|
| `vib render` | Print the shell code of all profiles in your config file |
| `vib render KIND NAME` | Print the shell code of one profile or expression set |
| `vib get KIND [NAME]...` | List resources of one kind, sorted by name |
| `vib get all` | List the resources of every kind in one namespace |
| `vib describe NAME` | Show the source and the profiles of a resource, or the source and the state of an installed file |
| `vib describe PATH` | Show the source and the state of an installed file, for example `vib describe ~/.local/bin/morning` |
| `vib grep PATTERN` | Search your resource files, scripts, config files and notes with a regular expression |
| `vib lint DIRECTORY` | Check the files of one repository, or of all repositories in a directory |
| `vib lsp` | Start the language server. Your editor runs this command |
| `vib setup` | Write the config file and do everything that `vib sync` does |
| `vib sync` | Install the shell code, scripts and files of all profiles in your config file, and remove the ones that no profile uses anymore |
| `vib diff` | Show the changes of `vib sync` and change nothing |
| `vib edit NAME` | Open the YAML file of a resource in your editor and report invalid resources afterwards |
| `vib edit NAME FILE` | Open one file of a script set, file set or doc set, for example `vib edit common morning` |

`vib describe` reads a text with a slash as a path from the current directory. A text
without a slash is the name of a resource or of an installed file.

`KIND` is `docset`, `expressionset`, `fileset`, `profile`, `resolver` or `scriptset`. You
can write it in upper or lower case. `vib render` accepts only `expressionset` and
`profile`.

`vib get` prints a table by default. Use `--output` to get `json`, `yaml` or `name`
instead. If you give exactly one name, `json` and `yaml` print a single object.
Otherwise they print a list.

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
| `repositories` | The repositories that vib reads. vib ignores all other directories |
| `namespace` | Name of the directory in `~/.local/share/vib` that contains the repository. Use at least two lowercase letters and digits, with single dashes between words, for example `team-a` |
| `address` | Address of the Git repository. Leave the key out for a repository that exists only on this machine. No command uses it yet |
| `profile` | Name of the profile to use from this repository |

`vib setup` changes this file for you:

| Goal | Command |
|---|---|
| Add a repository | `vib setup --namespace=team-a --repository=git@github.com:team/setup.git --profile=linux` |
| Add a repository that exists only on this computer, or remove its address | `vib setup --namespace=notes --local-only --profile=laptop` |
| Use another profile | `vib setup --profile=wsl` |
| Use another profile of another repository | `vib setup --namespace=team-a --profile=wsl` |
| Change the address, or add one to a repository without an address | `vib setup --repository=git@github.com:you/your-setup.git` |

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
- vib stops if you removed a repository from the config file while its files are still
  installed.
- vib changes your shell file only if you sync the repository of `defaultNamespace`.
- vib stops if a file of `team-a` would overwrite a file that another repository installed.
  The usual reason is a file that you moved from one repository to another. Run
  `vib sync` without a namespace to move the installed file.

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

## Installed files

| Key | Kind | Description |
|---|---|---|
| `shellFile` | `Profile` | File in your home directory that loads your profiles in every new shell. vib uses the value from the profile of `defaultNamespace` |
| `comment` | `ScriptSet` and `FileSet` | Start of a comment line, for example `#`. vib adds a comment with the path of the source to each installed file. Use `none` for files without comments, for example JSON |
| `replacesSystemCommand` | Script in a `ScriptSet` | Set it to `true` to install a script with the name of a system command such as `ls` |
| `writable` | `FileSet` | Set it to `true` if a program changes the files itself |

vib stores a list of its installed files in `~/.local/state/vib`. It never overwrites
or deletes any other file.

`vib sync` also installs the shell code of your expression sets:

| File | Content |
|---|---|
| `~/.local/state/vib/shell/NAMESPACE.sh` | The aliases, functions and variables of one repository |
| `~/.local/state/vib/shell.sh` | Loads the files of all repositories in the order of `repositories` |

A new shell loads only these files and does not start vib, so a new alias works after
`vib sync`. Before `vib sync` changes a file, `bash -n` checks the syntax of the shell code.
If one entry contains a mistake, all files stay as they are, and new shells still work.

A function can use an extended pattern such as `!(a)` only after the command
`shopt -s extglob`. Add this command as an entry of the resolver `plain` to an earlier set
of the same profile. `vib lint` and `vib sync` report a pattern without this command.

If you open an installed file with this comment, your editor shows a warning with the
command that opens the source, for example `vib edit common morning`.

If you edited an installed file, `vib sync` stops. Copy your edit to the source, delete
the installed file and run `vib sync` again.

If you edited the vib block in your shell file, `vib sync` prints an error for each
edited line and shows which lines get lost. Answer `n` to change nothing, and move your
lines outside of the block. `vib sync --force` overwrites the block without a question
and prints the lost lines.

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
| `src/controller/machine_controller.rs` | `setup`, `sync`, `diff` and `describe` |
| `src/util/bash_mistakes.rs` | Command that finds invalid shell code with `bash -n` |
| `src/util/config_text.rs` | Changes of the config file that keep all comments |
| `src/util/generated_shell_code.rs` | Path and content of the shell code that new shells load |
| `src/util/installed_file.rs` | Path, mode and comment of an installed file |
| `src/util/shell_block.rs` | The vib block in the shell file |
| `src/util/written_resource.rs` | Kind and name of each resource in a file, also if the file is invalid |
| `src/util/resource_mistakes.rs` | Checks that a schema cannot express |
| `src/util/shell_text.rs` | Shell quoting and resolver templates |
| `src/driver/cli/cli.yaml` | Commands |
| `src/driver/lsp/lsp.yaml` | File patterns of the language server |
| `e2e/cases.yaml` | End-to-end tests |

Run `forge build` after you change a YAML file.
