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

const NO_COMMENT: &str = "none";

#[derive(Clone, Copy)]
pub struct SourceFile<'a> {
    pub path: &'a str,
    pub mode: u32,
    pub content: &'a [u8],
}

#[derive(Debug, Clone, PartialEq)]
pub struct InstalledFile {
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
        path: file.path.to_string(),
        mode,
        content: with_origin(file, origin)?,
    })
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
    let line = format!("{comment} Managed by vib. Source: {directory}/{path}\n");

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
