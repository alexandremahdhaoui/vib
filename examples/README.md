# Examples

The [`resources`](./resources) directory contains one resource per file. The
`examples` stage in `forge.yaml` checks these files with `vib lint examples`.

| File | Content |
|---|---|
| [`alias.yaml`](./resources/alias.yaml) | Common aliases |
| [`env.yaml`](./resources/env.yaml) | Environment variables |
| [`git.yaml`](./resources/git.yaml) | Aliases for Git |
| [`kubectl-aliases.yaml`](./resources/kubectl-aliases.yaml) | Aliases for `kubectl` |
| [`kubectl.yaml`](./resources/kubectl.yaml) | Functions for `kubectl` |
| [`myprofile.yaml`](./resources/myprofile.yaml) | A profile with `env`, `alias` and `kubectl` |

Run this command to print the shell code of the profile:

```sh
vib render profile myprofile --namespace private --resources-dir examples/resources
```
