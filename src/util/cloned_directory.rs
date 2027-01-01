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

use std::collections::BTreeSet;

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

#[derive(Debug, Clone, PartialEq)]
pub struct StateOfClone {
    pub own_commits: usize,
    pub new_commits: usize,
    pub has_local_changes: bool,
    pub is_without_a_commit: bool,
    pub branch: String,
    pub branch_of_the_server: String,
    pub newest: String,
}

impl StateOfClone {
    pub fn read(counts: &str, status: &str, newest_and_branch: &str) -> Option<Self> {
        let (own, new) = counts.trim().split_once('\t')?;
        let (newest, branch_of_the_server) = newest_and_branch.trim().split_once(' ')?;
        let branch = status
            .lines()
            .find_map(|line| line.strip_prefix("# branch.head "))?;

        Some(Self {
            own_commits: own.parse().ok()?,
            new_commits: new.parse().ok()?,
            has_local_changes: status.lines().any(is_local_change),
            is_without_a_commit: is_without_a_commit(status),
            branch: branch.to_string(),
            branch_of_the_server: branch_of_the_server.strip_prefix("origin/")?.to_string(),
            newest: newest.to_string(),
        })
    }

    fn obstacle(&self) -> Option<(&'static str, String)> {
        if self.has_local_changes {
            return Some(("has", "local changes".to_string()));
        }

        if self.own_commits > 0 {
            let commits = number_of_commits(self.own_commits);

            return Some(("has", format!("{commits} that the server does not have")));
        }

        (self.branch != self.branch_of_the_server).then(|| {
            (
                "is",
                format!("not on the branch {}", self.branch_of_the_server),
            )
        })
    }

    pub fn reason_to_stay(&self) -> Option<String> {
        self.obstacle()
            .map(|(verb, obstacle)| format!("it {verb} {obstacle}"))
    }

    pub fn text(&self) -> String {
        let new = match self.new_commits {
            0 => String::new(),
            count => format!(", {} behind", number_of_commits(count)),
        };
        let next = match self.obstacle() {
            Some((_, obstacle)) => format!(", {obstacle}"),
            None if self.new_commits > 0 => ", run vib sync".to_string(),
            None => String::new(),
        };

        format!("cloned{new}{next}")
    }
}

fn is_local_change(line: &str) -> bool {
    let is_a_submodule_on_another_commit = line.starts_with("1 .M SC.. ");

    !line.starts_with('#') && !is_a_submodule_on_another_commit
}

pub fn is_without_a_commit(status: &str) -> bool {
    status.lines().any(|line| line == "# branch.oid (initial)")
}

pub fn ignored_file_in_the_way(ignored: &str, added: &str) -> Option<String> {
    let paths = |text| -> BTreeSet<&str> {
        str::split_terminator(text, '\0')
            .map(|path| path.trim_end_matches('/'))
            .collect()
    };
    let (ignored, added) = (paths(ignored), paths(added));
    let is_below_an_added_path =
        |file: &&str| path_and_parents(file).any(|path| added.contains(path));

    added
        .iter()
        .flat_map(|file| path_and_parents(file))
        .find(|path| ignored.contains(path))
        .or_else(|| ignored.iter().copied().find(is_below_an_added_path))
        .map(String::from)
}

fn path_and_parents(path: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(Some(path), |path| {
        path.rsplit_once('/').map(|(parent, _)| parent)
    })
}

pub fn number_of_commits(count: usize) -> String {
    match count {
        1 => "1 commit".to_string(),
        _ => format!("{count} commits"),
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
    fn a_clone_moves_forward_only_without_changes_and_commits_of_the_user() {
        let clean = "# branch.oid a1\n# branch.head main\n# branch.ab +0 -3\n";

        for (counts, status, reason, text) in [
            ("0\t0\n", clean, None, "cloned"),
            (
                "0\t3\n",
                clean,
                None,
                "cloned, 3 commits behind, run vib sync",
            ),
            (
                "0\t1\n",
                "# branch.head main\n1 .M N... 100644 100644 100644 a1 a1 notes\n",
                Some("it has local changes"),
                "cloned, 1 commit behind, local changes",
            ),
            (
                "0\t0\n",
                "# branch.head main\n? new\n",
                Some("it has local changes"),
                "cloned, local changes",
            ),
            (
                "0\t1\n",
                "# branch.head main\n1 .M SC.. 160000 160000 160000 a1 a1 part\n",
                None,
                "cloned, 1 commit behind, run vib sync",
            ),
            (
                "0\t1\n",
                "# branch.head main\n1 .M SCM. 160000 160000 160000 a1 a1 part\n",
                Some("it has local changes"),
                "cloned, 1 commit behind, local changes",
            ),
            (
                "2\t3\n",
                clean,
                Some("it has 2 commits that the server does not have"),
                "cloned, 3 commits behind, 2 commits that the server does not have",
            ),
            (
                "0\t3\n",
                "# branch.head trial\n",
                Some("it is not on the branch main"),
                "cloned, 3 commits behind, not on the branch main",
            ),
            (
                "0\t3\n",
                "# branch.head (detached)\n",
                Some("it is not on the branch main"),
                "cloned, 3 commits behind, not on the branch main",
            ),
        ] {
            let state = StateOfClone::read(counts, status, "b2 origin/main\n").unwrap();

            assert_eq!(
                state.reason_to_stay().as_deref(),
                reason,
                "{counts}{status}"
            );
            assert_eq!(state.text(), text);
            assert_eq!(state.newest, "b2");
        }
    }

    #[test]
    fn an_ignored_file_is_in_the_way_of_an_equal_path_a_parent_and_a_child() {
        for (ignored, added, file) in [
            ("", "data\0", None),
            ("data\0", "", None),
            ("data\0", "data\0", Some("data")),
            ("data\0", "data/x\0", Some("data")),
            ("data/x\0", "data\0", Some("data/x")),
            ("a/part/\0", "a/part\0", Some("a/part")),
            ("data\0", "database\0data2/x\0", None),
            ("build/a\0", "build/b\0", None),
            ("a\nb\0", "a\0b\0", None),
        ] {
            let found = ignored_file_in_the_way(ignored, added);

            assert_eq!(found.as_deref(), file, "{ignored:?} {added:?}");
        }
    }

    #[test]
    fn an_incomplete_answer_of_git_gives_no_state() {
        let status = "# branch.head main\n";

        for (counts, status, newest) in [
            ("", status, "b2 origin/main\n"),
            ("0 3\n", status, "b2 origin/main\n"),
            ("0\t3\n", "", "b2 origin/main\n"),
            ("0\t3\n", status, ""),
            ("0\t3\n", status, "b2 \n"),
        ] {
            assert_eq!(StateOfClone::read(counts, status, newest), None);
        }
    }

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
