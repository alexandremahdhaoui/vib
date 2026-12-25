# Usage of vib

`vib` reads the resource files of one namespace. No command changes a file yet.

| Command | Effect |
|---|---|
| `vib render KIND NAME` | prints the shell text of a profile or of an expression set |
| `vib get KIND [NAME]...` | prints the resources of one kind as a table, sorted by name. `--output` chooses `json`, `name`, `table` or `yaml` |
| `vib grep PATTERN` | prints every line of the resource files that fits a regular expression |
| `vib lint DIRECTORY` | checks the resource files of one repository or of all repositories in the directory and prints the mistakes |
| `vib lsp` | starts the language server, and an editor runs this command |

`vib get` with exactly one name prints one object as `json` and as `yaml`. Without
a name and with several names, both formats print a list.

A namespace is one git repository in `~/.local/share/vib`, and its files stand in
the directory `resources`. `vib render`, `vib get` and `vib grep` need the name of
the namespace. Write the name into `~/.config/vib/config.yaml`, into the variable
`VIB_NAMESPACE` or behind the flag `--namespace`.

One run of `vib` reads one repository and the built-in resolvers. A resource that
names a set or a resolver of another namespace is a mistake. `vib lint` prints the
mistake with its line, and the other commands refuse the file. Copy the resource
into your repository, or choose the other namespace with `--namespace`.

## Resolvers

A resolver is a template that turns a name and a value into shell text. The
namespace `vib-system` holds five built-in resolvers.

| Resolver | Shell text |
|---|---|
| `alias` | `alias NAME='VALUE'` |
| `environment` | `NAME="VALUE"` |
| `environment-exported` | `NAME="VALUE"` and `export NAME` |
| `function` | a function with the value as its body |
| `plain` | the name without a change |

A template of an own resolver holds one place for each entry in `fmtArguments`.

| Place | Text |
|---|---|
| `%s` | the text without a change |
| `%q` | the text in double quotes. `$HOME` and `$(date)` still work |
| `%l` | the text in single quotes. The shell changes nothing |
| `%%` | a percent sign |

vib never changes the text inside `$( )`. vib refuses a command inside `$( )`
that holds `case`, `<<`, `$'` or a backtick, because vib cannot be sure where
such a command ends. Move the command into a function and call the function
inside `$( )`.

vib does not know the full grammar of bash. A function with an open backtick,
or with `if` and without `fi`, passes `vib lint`. bash then ignores every line
after the function.

## Files of the crate

A person writes these files. Every other file below `src` is generated.

| File | Holds |
|---|---|
| `api/resource.v1alpha1.yaml` | the keys of a resource file |
| `controllers.yaml` | the settings, the types, the controllers and the errors |
| `src/controller/resource_controller.rs` | the shell text, the selection by kind and name, and the search |
| `src/controller/validation_controller.rs` | the mistakes that an editor marks |
| `src/util/resource_mistakes.rs` | the rules that no schema can describe |
| `src/util/shell_text.rs` | the quotes of the shell and the template of a resolver |
| `src/driver/cli/cli.yaml` | the commands |
| `src/driver/lsp/lsp.yaml` | the files that the language server handles |
| `e2e/cases.yaml` | the end to end cases |

Run `forge build` after a change to one of the YAML files.
