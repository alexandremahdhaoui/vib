# Language server of vib

`lsp.yaml` names the resource files and the controller method that finds their
mistakes. The generator `lsp-rust` writes every Rust file of this directory. The
same method serves the command `vib lint DIRECTORY`, so Neovim and the terminal
show the same mistakes.

The directory is one repository, or the directory that holds the repositories of
all namespaces.
