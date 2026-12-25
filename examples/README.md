# Examples

Each file in the directory [`resources`](./resources) holds one resource of vib.
The command `vib lint examples` finds no mistake in the files, and the stage
`examples` of `forge.yaml` runs this command.

| File | Resource |
|---|---|
| [`alias.yaml`](./resources/alias.yaml) | an `ExpressionSet` with common aliases |
| [`env.yaml`](./resources/env.yaml) | an `ExpressionSet` with environment variables |
| [`git.yaml`](./resources/git.yaml) | an `ExpressionSet` with aliases for Git |
| [`kubectl-aliases.yaml`](./resources/kubectl-aliases.yaml) | an `ExpressionSet` with aliases for `kubectl` |
| [`kubectl.yaml`](./resources/kubectl.yaml) | an `ExpressionSet` with functions for `kubectl` |
| [`myprofile.yaml`](./resources/myprofile.yaml) | a `Profile` that names the sets `env`, `alias` and `kubectl` |

Print the shell text of the profile.

```sh
vib render profile myprofile --namespace private --resources-dir examples/resources
```
