// Copyright 2026 Alexandre Mahdhaoui
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

use crate::util::shell_text::argument;

const NO_COMMENT: &str = "none";

const MARK: &str = " Managed by vib. Source: ";

#[derive(Clone, Copy)]
pub struct SourceFile<'a> {
    pub path: &'a str,
    pub mode: u32,
    pub content: &'a [u8],
}

#[derive(Debug, Clone, PartialEq)]
pub struct InstalledFile {
    pub source: String,
    pub path: String,
    pub mode: u32,
    pub content: Vec<u8>,
}

pub struct Origin<'a> {
    pub directory: &'a str,
    pub comment: &'a str,
}

pub fn installed_script(file: SourceFile, origin: &Origin) -> Result<InstalledFile, String> {
    Ok(InstalledFile {
        source: format!("{}/{}", origin.directory, file.path),
        path: format!(".local/bin/{}", file.path),
        mode: 0o555,
        content: with_origin(file, origin)?,
    })
}

pub fn installed_file(
    file: SourceFile,
    origin: &Origin,
    writable: bool,
) -> Result<InstalledFile, String> {
    let is_executable = file.mode & 0o100 != 0;
    let mode = match (writable, is_executable) {
        (false, false) => 0o444,
        (false, true) => 0o555,
        (true, false) => 0o644,
        (true, true) => 0o755,
    };

    Ok(InstalledFile {
        source: format!("{}/{}", origin.directory, file.path),
        path: file.path.to_string(),
        mode,
        content: with_origin(file, origin)?,
    })
}

#[derive(Debug, PartialEq)]
pub struct Source<'a> {
    pub line: i64,
    pub end_column: i64,
    pub path: &'a str,
    namespace: &'a str,
    set: &'a str,
    file: &'a str,
}

pub fn source_in(text: &str) -> Option<Source<'_>> {
    let has_an_interpreter = text.starts_with("#!");
    let line = text.lines().nth(usize::from(has_an_interpreter))?;
    let (comment, path) = line.split_once(MARK)?;
    let is_a_comment = !comment.is_empty() && !comment.contains(char::is_alphanumeric);
    let mut parts = path.splitn(4, '/');
    let (namespace, directory) = (parts.next()?, parts.next()?);
    let (set, file) = (parts.next()?, parts.next()?);
    let is_a_name = |name: &str| !name.is_empty() && !name.starts_with('-');
    let is_written_by_vib = is_a_comment
        && ["files", "scripts"].contains(&directory)
        && [namespace, set, file].into_iter().all(is_a_name)
        && !path.contains(char::is_control);

    is_written_by_vib.then(|| Source {
        line: i64::from(has_an_interpreter) + 1,
        end_column: i64::try_from(line.chars().count()).unwrap_or(i64::MAX - 1) + 1,
        path,
        namespace,
        set,
        file,
    })
}

impl Source<'_> {
    pub fn edit_command(&self, default_namespace: &str) -> String {
        let command = format!("vib edit {} {}", argument(self.set), argument(self.file));

        if self.namespace == default_namespace {
            command
        } else {
            format!("{command} --namespace={}", argument(self.namespace))
        }
    }
}

impl InstalledFile {
    pub fn is_called(&self, name: &str) -> bool {
        self.source.splitn(4, '/').last() == Some(name)
    }
}

pub fn without_dots(path: &str) -> Option<String> {
    let mut parts = Vec::new();

    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(part),
        }
    }

    Some(parts.join("/"))
}

fn with_origin(file: SourceFile, origin: &Origin) -> Result<Vec<u8>, String> {
    let Origin { directory, comment } = origin;
    let path = file.path;

    if *comment == NO_COMMENT {
        return Ok(file.content.to_vec());
    }

    let text = std::str::from_utf8(file.content).map_err(|_| {
        format!("{directory}/{path} is not a text file, set comment to none in its set")
    })?;
    let line = format!("{comment}{MARK}{directory}/{path}\n");

    let (first, rest) = match text.split_once('\n') {
        Some((first, rest)) if first.starts_with("#!") => (format!("{first}\n"), rest),
        None if text.starts_with("#!") => (format!("{text}\n"), ""),
        _ => (String::new(), text),
    };

    Ok(format!("{first}{line}{rest}").into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORIGIN: Origin = Origin {
        directory: "private/scripts/common",
        comment: "#",
    };

    const BINARY: SourceFile = SourceFile {
        path: "morning",
        mode: 0o644,
        content: &[0xff, 0x00],
    };

    fn file(mode: u32, content: &str) -> SourceFile<'_> {
        SourceFile {
            path: "morning",
            mode,
            content: content.as_bytes(),
        }
    }

    fn text(installed: Result<InstalledFile, String>) -> String {
        String::from_utf8(installed.unwrap().content).unwrap()
    }

    #[test]
    fn the_source_stands_below_the_interpreter_or_in_the_first_line() {
        let line = "# Managed by vib. Source: private/scripts/common/morning\n";

        for (content, expected) in [
            (
                "#!/bin/sh\necho hi\n",
                format!("#!/bin/sh\n{line}echo hi\n"),
            ),
            ("#!/bin/sh", format!("#!/bin/sh\n{line}")),
            ("echo hi", format!("{line}echo hi")),
            ("", line.to_string()),
        ] {
            assert_eq!(
                text(installed_script(file(0o644, content), &ORIGIN)),
                expected
            );
        }
    }

    #[test]
    fn only_a_copy_with_the_comment_of_vib_names_its_source() {
        for content in ["#!/bin/sh\necho hi\n", "echo hi\n"] {
            let copy = text(installed_script(file(0o644, content), &ORIGIN));
            let source = source_in(&copy).unwrap();

            assert_eq!(source.line, i64::from(content.starts_with("#!")) + 1);
            assert_eq!(source.path, "private/scripts/common/morning");
            assert_eq!(source.edit_command("private"), "vib edit common morning");
            assert_eq!(
                source.edit_command("team"),
                "vib edit common morning --namespace=private"
            );
            assert_eq!(source_in(content), None);
        }

        for no_copy in [
            "",
            "#!/bin/sh",
            "The first line is: # Managed by vib. Source: a\n",
            "The first line is: # Managed by vib. Source: a/files/b/c\n",
            "\n# Managed by vib. Source: a/files/b/c\n",
            "# Managed by vib. Source: \n",
            "# Managed by vib. Source: foo\n",
            "# Managed by vib. Source: a/docs/b/c\n",
            "# Managed by vib. Source: a/files//c\n",
            "# Managed by vib. Source: a/files/b/\n",
            "# Managed by vib. Source: a/files/b/--shell-program=/tmp/x\n",
            "# Managed by vib. Source: a/files/b/c\u{1b}d\n",
        ] {
            assert_eq!(source_in(no_copy), None, "{no_copy}");
        }
    }

    #[test]
    fn the_edit_command_quotes_each_name_for_the_shell() {
        for (path, expected) in [
            ("a/files/dots/my tool", "vib edit dots 'my tool'"),
            ("a/files/v/a;rm -rf x", "vib edit v 'a;rm -rf x'"),
            ("a/files/v/it's", r"vib edit v 'it'\''s'"),
            ("a/files/v/.config/$(id)", "vib edit v '.config/$(id)'"),
            ("b c/files/v/d", "vib edit v d --namespace='b c'"),
        ] {
            let text = format!("# Managed by vib. Source: {path}\n");

            assert_eq!(source_in(&text).unwrap().edit_command("a"), expected);
        }
    }

    #[test]
    fn an_installed_file_is_called_by_its_name_and_not_by_a_path() {
        let installed = installed_script(file(0o644, "echo hi"), &ORIGIN).unwrap();

        for (name, expected) in [
            ("morning", true),
            ("evening", false),
            ("common", false),
            ("/tmp/.local/bin/morning", false),
            (".local/bin/morning", false),
        ] {
            assert_eq!(installed.is_called(name), expected, "{name}");
        }
    }

    #[test]
    fn a_path_loses_its_dots_and_never_leaves_its_directory() {
        for (path, expected) in [
            ("project/../.tmux.conf", Some(".tmux.conf")),
            ("./.local//bin/./morning", Some(".local/bin/morning")),
            ("project/../../ada/.tmux.conf", None),
        ] {
            assert_eq!(without_dots(path).as_deref(), expected, "{path}");
        }
    }

    #[test]
    fn a_file_without_comments_keeps_every_byte() {
        let origin = Origin {
            comment: "none",
            ..ORIGIN
        };

        let installed = installed_file(BINARY, &origin, false).unwrap();

        assert_eq!(installed.content, [0xff, 0x00]);
    }

    #[test]
    fn a_binary_file_gets_no_comment_and_is_refused() {
        assert_eq!(
            installed_script(BINARY, &ORIGIN).unwrap_err(),
            "private/scripts/common/morning is not a text file, set comment to none in its set"
        );
    }

    #[test]
    fn only_a_writable_set_gives_copies_that_a_program_can_change() {
        for (writable, mode, expected) in [
            (false, 0o644, 0o444),
            (false, 0o755, 0o555),
            (true, 0o600, 0o644),
            (true, 0o755, 0o755),
        ] {
            let installed = installed_file(file(mode, "a"), &ORIGIN, writable).unwrap();

            assert_eq!(installed.mode, expected);
        }
    }
}
