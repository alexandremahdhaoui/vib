# Usage of vib

## Commands

No command changes your files yet.

| Command | Description |
|---|---|
| `vib render KIND NAME` | Print the shell code of a profile or an expression set |
| `vib get KIND [NAME]...` | List resources of one kind, sorted by name |
| `vib grep PATTERN` | Search resource files with a regular expression |
| `vib lint DIRECTORY` | Check the files of one repository, or of all repositories in a directory |
| `vib lsp` | Start the language server. Your editor runs this command |

`KIND` is `expressionset`, `profile` or `resolver`. You can write it in upper or
lower case.

`vib get` prints a table by default. Use `--output` to get `json`, `yaml` or `name`
instead. If you give exactly one name, `json` and `yaml` print a single object.
Otherwise they print a list.

## Namespaces

A namespace is a Git repository in `~/.local/share/vib`. Its YAML files are in the
`resources` directory of the repository. `render`, `get` and `grep` work on one
namespace. You can set it in three ways:

- `namespace: private` in `~/.config/vib/config.yaml`
- the environment variable `VIB_NAMESPACE`
- the flag `--namespace`

A repository can only use its own resources and the built-in resolvers. If a
profile refers to an expression set from another namespace, `vib lint` reports an
error, and the other commands stop. To fix it, copy the expression set into your
repository and remove `namespace` from the reference.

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

vib does not check the full syntax of bash. For example, `vib lint` does not find
a missing `fi` in a function. bash then ignores all lines after that function.

## Development

Most files in `src` are generated. These are the files that you edit:

| File | Content |
|---|---|
| `api/resource.v1alpha1.yaml` | Schema of the resource files |
| `controllers.yaml` | Settings, types, controllers and error messages |
| `src/controller/resource_controller.rs` | `render`, `get` and `grep` |
| `src/controller/validation_controller.rs` | `lint` and the errors in the editor |
| `src/util/resource_mistakes.rs` | Checks that a schema cannot express |
| `src/util/shell_text.rs` | Shell quoting and resolver templates |
| `src/driver/cli/cli.yaml` | Commands |
| `src/driver/lsp/lsp.yaml` | File patterns of the language server |
| `e2e/cases.yaml` | End-to-end tests |

Run `forge build` after you change a YAML file.
