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

use super::addresses::has_a_user_or_a_password;

const DIRECTORIES_OF_VIB: [&str; 4] = [
    ".config/vib",
    ".local/bin",
    ".local/share/vib",
    ".local/state/vib",
];

const SIGNS_OF_THE_SHELL: [char; 5] = ['$', '*', '?', '[', '\\'];

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ClonedKind {
    ForgeWorkspace,
    Repository,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClonedDirectory {
    pub kind: ClonedKind,
    pub name: String,
    pub source: String,
    pub address: String,
    pub path: String,
}

impl ClonedDirectory {
    pub fn title(&self) -> String {
        let kind = match self.kind {
            ClonedKind::ForgeWorkspace => "forge workspace",
            ClonedKind::Repository => "repository",
        };

        format!("the {kind} \"{}\"", self.name)
    }
}

pub fn mistake_in_address(address: &str) -> Option<String> {
    if has_a_user_or_a_password(address) {
        return Some("cannot use an address with a user name, a password or a token, use an SSH address or the credential helper of git".to_string());
    }

    let is_complete = address.starts_with('/') || address.contains(':');

    (!is_complete || address.starts_with('-')).then(|| {
        format!("invalid address {address:?}, expected an address such as https://github.com/tmux-plugins/tpm")
    })
}

pub fn mistake_in_path(path: &str) -> Option<String> {
    let is_wrong = |part: &str| matches!(part, "" | "." | "..");
    let is_special = |letter: char| letter.is_control() || SIGNS_OF_THE_SHELL.contains(&letter);

    if path.starts_with('~') || path.split('/').any(is_wrong) || path.contains(is_special) {
        return Some(format!(
            "invalid path {path:?}, expected a path that starts in your home directory, for example .tmux/plugins/tpm"
        ));
    }

    let used = DIRECTORIES_OF_VIB
        .iter()
        .find(|directory| do_overlap(directory, path))?;

    Some(format!(
        "cannot use the path {path:?}, because vib writes its own files into ~/{used}"
    ))
}

pub fn do_overlap(one: &str, other: &str) -> bool {
    let contains = |directory: &str, path: &str| {
        path.strip_prefix(directory)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    };

    contains(one, other) || contains(other, one)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_correct_address_and_a_correct_path_have_no_mistake() {
        for address in [
            "https://github.com/tmux-plugins/tpm",
            "git@github.com:you/notes.git",
            "ssh://git@example.org/notes",
            "file:///srv/notes",
            "/srv/notes",
        ] {
            assert_eq!(mistake_in_address(address), None, "{address}");
        }

        for path in [".tmux/plugins/tpm", "notes", ".config/vibrant", "a~b/c d"] {
            assert_eq!(mistake_in_path(path), None, "{path}");
        }
    }

    #[test]
    fn an_address_that_git_cannot_clone_from_everywhere_is_refused() {
        for address in ["", "tpm", "tmux-plugins/tpm", "--upload-pack=a:b"] {
            let mistake = mistake_in_address(address).unwrap();

            assert!(mistake.starts_with("invalid address"), "{mistake}");
        }

        let mistake = mistake_in_address("https://invented-token@example.org/notes").unwrap();

        assert!(!mistake.contains("invented-token"), "{mistake}");
    }

    #[test]
    fn a_path_outside_of_the_home_directory_or_with_a_sign_of_the_shell_is_refused() {
        for path in [
            "", "/srv", "~/.tmux", "a/../b", "./a", "a//b", "a/", "$HOME/a", "a*", "a\nb",
        ] {
            let mistake = mistake_in_path(path).unwrap();

            assert!(mistake.starts_with("invalid path"), "{path}: {mistake}");
        }
    }

    #[test]
    fn a_path_that_overlaps_a_directory_of_vib_is_refused() {
        for path in [".config", ".config/vib", ".local/share/vib/team", ".local"] {
            let mistake = mistake_in_path(path).unwrap();

            assert!(mistake.starts_with("cannot use the path"), "{mistake}");
        }
    }

    #[test]
    fn two_paths_overlap_when_one_is_inside_the_other() {
        for (one, other, want) in [
            ("a", "a", true),
            ("a", "a/b", true),
            ("a/b", "a", true),
            ("a", "ab", false),
            ("a/b", "a/c", false),
        ] {
            assert_eq!(do_overlap(one, other), want, "{one} {other}");
        }
    }
}
