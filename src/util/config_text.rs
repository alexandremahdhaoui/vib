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

use regex::Regex;
use rust_lsp_common::types::document::Place;
use serde::Deserialize;
use serde_saphyr::{Location, Spanned};

use super::addresses::has_a_user_or_a_password;
use super::resource_mistakes::{mistake_at, Mistake};
use super::resource_text::Word;

const PATTERN_OF_NAMES: &str = "^[a-z][a-z0-9]+(-[a-z0-9]+)*$";

const USER_IN_ADDRESS: &str = "cannot use an address with a user name, a password or a token, use an SSH address or the credential helper of git";

const WORDS_WITH_ANOTHER_TYPE: [&str; 8] = ["false", "n", "no", "null", "off", "on", "true", "y"];

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub namespace: String,
    pub address: Option<String>,
    pub profile: String,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Config {
    default_namespace: Option<Spanned<String>>,
    insecure_skip_signature_verify: Option<Spanned<bool>>,
    repositories: Vec<WrittenEntry>,
}

#[derive(Deserialize)]
struct WrittenEntry {
    namespace: Spanned<String>,
    address: Option<Spanned<String>>,
    profile: Spanned<String>,
}

impl WrittenEntry {
    fn lines(&self) -> impl Iterator<Item = usize> + '_ {
        [
            Some(&self.namespace),
            self.address.as_ref(),
            Some(&self.profile),
        ]
        .into_iter()
        .flatten()
        .map(|value| usize::try_from(value.referenced.line()).unwrap_or(usize::MAX))
    }
}

pub fn entries_in(text: &str) -> Option<Vec<Entry>> {
    config_in(text).as_ref().map(entries_of)
}

pub fn default_namespace_in(text: &str) -> Option<String> {
    Some(config_in(text)?.default_namespace?.value)
}

pub fn skips_signatures_in(text: &str) -> Option<bool> {
    Some(config_in(text)?.insecure_skip_signature_verify?.value)
}

pub fn with_entry(text: &str, entry: &Entry) -> Option<String> {
    let config = config_in(text)?;
    let mut wanted = entries_of(&config);
    let present = wanted
        .iter()
        .position(|present| present.namespace == entry.namespace);

    let new = match present {
        Some(position) => {
            wanted[position] = entry.clone();
            with_changed_entry(text, &config.repositories[position], entry)
        }
        None => {
            wanted.push(entry.clone());
            with_added_entry(text, &config, entry)
        }
    };
    let (new, default) = match config.default_namespace {
        Some(default) => (new, default.value),
        None => {
            let first = wanted.first()?.namespace.clone();

            let added = format!("defaultNamespace: {}\n", scalar(&first));

            (with_added_lines(&new, 0, &added), first)
        }
    };
    let written = config_in(&new)?;
    let has_the_default = written.default_namespace.as_ref()?.value == default;

    (entries_of(&written) == wanted && has_the_default).then_some(new)
}

pub fn with_skipped_signatures(text: &str, is_skipped: bool) -> Option<String> {
    let config = config_in(text)?;
    let new = match &config.insecure_skip_signature_verify {
        Some(present) if present.value == is_skipped => text.to_string(),
        Some(present) => with_value(text, present.referenced, &is_skipped.to_string()),
        None if !is_skipped => text.to_string(),
        None => {
            let line = config.default_namespace?.referenced.line();
            let added = "insecureSkipSignatureVerify: true\n";

            with_added_lines(text, usize::try_from(line).ok()?, added)
        }
    };
    let written = config_in(&new)?.insecure_skip_signature_verify;

    (written.is_some_and(|written| written.value) == is_skipped).then_some(new)
}

pub fn mistakes_in_config(text: &str) -> Vec<Mistake> {
    let repositories = config_in(text).unwrap_or_default().repositories;

    repositories
        .iter()
        .flat_map(|entry| {
            let namespace = Some(&entry.namespace)
                .filter(|namespace| !is_a_namespace(&namespace.value))
                .map(|namespace| {
                    let message = format!(
                        "invalid namespace \"{}\", expected a name such as team-a that matches the pattern {PATTERN_OF_NAMES}",
                        namespace.value.escape_debug()
                    );

                    mistake_at(&word(namespace), "namespace-name", message)
                });
            let address = entry
                .address
                .as_ref()
                .filter(|address| has_a_user_or_a_password(&address.value))
                .map(|address| {
                    let message = USER_IN_ADDRESS.to_string();

                    mistake_at(&word(address), "user-in-address", message)
                });

            namespace.into_iter().chain(address)
        })
        .collect()
}

pub fn is_a_namespace(name: &str) -> bool {
    Regex::new(PATTERN_OF_NAMES).is_ok_and(|pattern| pattern.is_match(name))
}

fn word(written: &Spanned<String>) -> Word {
    let number = |number: u64| usize::try_from(number).unwrap_or(usize::MAX);
    let column = number(written.referenced.column());

    Word {
        value: written.value.clone(),
        place: Place {
            line: number(written.referenced.line()),
            column,
            end_column: column.saturating_add(written.value.chars().count()),
        },
    }
}

fn config_in(text: &str) -> Option<Config> {
    if text.lines().all(is_blank) {
        return Some(Config::default());
    }

    serde_saphyr::from_str(text).ok()
}

fn is_blank(line: &str) -> bool {
    let line = line.trim();

    line.is_empty() || line.starts_with('#') || line == "---"
}

fn entries_of(config: &Config) -> Vec<Entry> {
    config
        .repositories
        .iter()
        .map(|entry| Entry {
            namespace: entry.namespace.value.clone(),
            address: entry.address.as_ref().map(|address| address.value.clone()),
            profile: entry.profile.value.clone(),
        })
        .collect()
}

fn with_changed_entry(text: &str, present: &WrittenEntry, entry: &Entry) -> String {
    let address = present.address.as_ref().zip(entry.address.as_ref());
    let mut changes: Vec<_> = address
        .into_iter()
        .chain([(&present.profile, &entry.profile)])
        .collect();
    changes.sort_by_key(|(present, _)| std::cmp::Reverse(offset(present.referenced)));

    let changed = changes
        .into_iter()
        .filter(|(present, wanted)| present.value != **wanted)
        .fold(text.to_string(), |text, (present, wanted)| {
            with_value(&text, present.referenced, &scalar(wanted))
        });

    match (&present.address, &entry.address) {
        (None, Some(address)) => with_added_address(&changed, &present.namespace, address),
        (Some(address), None) => without_line_of(&changed, address),
        _ => changed,
    }
}

fn without_line_of(text: &str, address: &Spanned<String>) -> String {
    let place = word(address).place;
    let has_the_key = |line: &str| {
        let before_the_value: String = line.chars().take(place.column.saturating_sub(1)).collect();

        before_the_value.contains("address")
    };

    (1..)
        .zip(text.split_inclusive('\n'))
        .filter(|(number, line)| *number != place.line || !has_the_key(line))
        .map(|(_, line)| line)
        .collect()
}

fn with_value(text: &str, place: Location, value: &str) -> String {
    let start = offset(place);
    let before: String = text.chars().take(start).collect();
    let after: String = text.chars().skip(start + length(place)).collect();

    format!("{before}{value}{after}")
}

fn with_added_address(text: &str, namespace: &Spanned<String>, address: &str) -> String {
    let line = usize::try_from(namespace.referenced.line()).unwrap_or(usize::MAX);
    let column = text
        .lines()
        .nth(line.saturating_sub(1))
        .and_then(|line| line.find("namespace"))
        .unwrap_or_default();
    let added = format!("{}address: {}\n", " ".repeat(column), scalar(address));

    with_added_lines(text, line, &added)
}

fn with_added_lines(text: &str, line: usize, added: &str) -> String {
    let first = text.split_inclusive('\n').next().unwrap_or_default();
    let line_end = if first.ends_with("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut before: String = text.split_inclusive('\n').take(line).collect();
    let after: String = text.split_inclusive('\n').skip(line).collect();

    if !before.is_empty() && !before.ends_with('\n') {
        before.push_str(line_end);
    }

    format!("{before}{}{after}", added.replace('\n', line_end))
}

fn with_added_entry(text: &str, config: &Config, entry: &Entry) -> String {
    let last = config
        .repositories
        .last()
        .and_then(|last| last.lines().max());
    let indentation = config
        .repositories
        .last()
        .and_then(|last| indentation_of_the_list(text, last))
        .unwrap_or("  ");
    let address = entry.address.as_ref().map_or_else(String::new, |address| {
        format!("{indentation}  address: {}\n", scalar(address))
    });
    let added = format!(
        "{indentation}- namespace: {}\n{address}{indentation}  profile: {}\n",
        scalar(&entry.namespace),
        scalar(&entry.profile)
    );

    match last {
        Some(line) => with_added_lines(text, line, &added),
        None => with_added_lines(text, usize::MAX, &format!("repositories:\n{added}")),
    }
}

fn indentation_of_the_list<'a>(text: &'a str, entry: &WrittenEntry) -> Option<&'a str> {
    let first = entry.lines().min()?;
    let line = text.lines().nth(first.checked_sub(1)?)?;
    let (indentation, _) = line.split_once('-')?;

    indentation.trim().is_empty().then_some(indentation)
}

fn offset(place: Location) -> usize {
    usize::try_from(place.span().offset()).unwrap_or(usize::MAX)
}

fn length(place: Location) -> usize {
    usize::try_from(place.span().len()).unwrap_or(0)
}

fn scalar(value: &str) -> String {
    let is_plain = value.starts_with(|first: char| first.is_ascii_alphabetic() || first == '/')
        && value
            .chars()
            .all(|letter| letter.is_ascii_alphanumeric() || "@:/._+-~".contains(letter))
        && !value.ends_with(':')
        && !WORDS_WITH_ANOTHER_TYPE.contains(&value.to_lowercase().as_str());

    if is_plain {
        return value.to_string();
    }

    format!("'{}'", value.replace('\'', "''"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TWO: &str = "# mine\ndataDir: /data # stays\ndefaultNamespace: team\nrepositories:\n    # the team\n    - namespace: team\n      address: \"git@a:é/b.git\" # é\n      profile: 'wsl' # laptop\n    - profile: mac\n      namespace: other\n      address: b\n# end\n";

    fn entry(namespace: &str, address: &str, profile: &str) -> Entry {
        Entry {
            namespace: namespace.to_string(),
            address: Some(address.to_string()),
            profile: profile.to_string(),
        }
    }

    #[test]
    fn a_repository_without_an_address_changes_its_profile_and_gets_an_address() {
        let text = "defaultNamespace: a\nrepositories:\n  - profile: one # mine\n    namespace: a # local\n  - namespace: b\n    profile: one\n";
        let local = Entry {
            namespace: "a".to_string(),
            address: None,
            profile: "two".to_string(),
        };

        assert_eq!(
            with_entry(text, &local),
            Some(text.replace("one # mine", "two # mine"))
        );
        assert_eq!(
            with_entry(text, &entry("a", "/b", "two")),
            Some(
                text.replace("one # mine", "two # mine")
                    .replace("# local\n", "# local\n    address: /b\n")
            )
        );
        assert_eq!(
            with_entry(text, &entry("c", "/c", "one")),
            Some(format!(
                "{text}  - namespace: c\n    address: /c\n    profile: one\n"
            ))
        );
        assert_eq!(
            mistakes_in_config("repositories:\n  - namespace: team-a\n    profile: one\n"),
            vec![]
        );
    }

    #[test]
    fn a_repository_loses_only_the_line_of_its_address() {
        let local = |namespace: &str, profile: &str| Entry {
            address: None,
            ..entry(namespace, "", profile)
        };
        let expected = TWO
            .replace("      address: \"git@a:é/b.git\" # é\n", "")
            .replace("'wsl'", "linux");

        assert_eq!(with_entry(TWO, &local("team", "linux")), Some(expected));

        for text in [
            "defaultNamespace: a\nrepositories:\n  - address: /b\n    namespace: a\n    profile: one\n",
            "defaultNamespace: a\nrepositories:\n  - {namespace: a, address: /b, profile: one}\n",
            "defaultNamespace: a\nrepositories:\n  - namespace: a\n    address:\n      /b\n    profile: one\n",
            "defaultNamespace: a\nrepositories:\n  - namespace: a\n    address: # mine\n      address\n    profile: one\n",
        ] {
            assert_eq!(with_entry(text, &local("a", "one")), None, "{text}");
        }
    }

    #[test]
    fn a_repository_loses_its_address_only_when_the_address_has_its_own_line() {
        let local = |namespace: &str, profile: &str| Entry {
            namespace: namespace.to_string(),
            address: None,
            profile: profile.to_string(),
        };

        assert_eq!(
            with_entry(TWO, &local("team", "mac")),
            Some(
                TWO.replace("      address: \"git@a:é/b.git\" # é\n", "")
                    .replace("'wsl'", "mac")
            )
        );

        for text in [
            "defaultNamespace: a\nrepositories:\n  - address: /a\n    namespace: a\n    profile: one\n",
            "defaultNamespace: a\nrepositories:\n  - {namespace: a, address: /a, profile: one}\n",
        ] {
            assert_eq!(with_entry(text, &local("a", "one")), None, "{text}");
        }
    }

    #[test]
    fn an_added_line_ends_like_the_first_line_of_the_file() {
        let windows = |text: &str| text.replace('\n', "\r\n");
        let text = "repositories:\n  - namespace: a\n    profile: one\n";
        let address = text.replace("a\n", "a\n    address: /b\n");
        let repository = "  - namespace: c\n    address: /c\n    profile: one\n";

        assert_eq!(
            with_entry(&windows(text), &entry("a", "/b", "one")),
            Some(windows(&format!("defaultNamespace: a\n{address}")))
        );
        assert_eq!(
            with_entry(windows(text).trim_end(), &entry("c", "/c", "one")),
            Some(windows(&format!("defaultNamespace: a\n{text}{repository}")))
        );
    }

    #[test]
    fn an_address_never_goes_into_a_repository_on_one_line() {
        let text = "defaultNamespace: a\nrepositories:\n  - {namespace: a, profile: b}\n";

        assert_eq!(with_entry(text, &entry("a", "/b", "b")), None);
    }

    #[test]
    fn a_new_file_gets_the_default_namespace_and_the_repository() {
        for text in ["", "# mine\n"] {
            let expected = format!("defaultNamespace: private\n{text}repositories:\n  - namespace: private\n    address: git@github.com:you/setup.git\n    profile: wsl\n");
            let entry = entry("private", "git@github.com:you/setup.git", "wsl");

            assert_eq!(with_entry(text, &entry), Some(expected.clone()));
            assert_eq!(with_entry(&expected, &entry), Some(expected));
        }
    }

    #[test]
    fn a_missing_default_namespace_becomes_the_first_repository() {
        let entries =
            "repositories:\n  - namespace: private\n    address: a\n    profile: laptop\n";

        for (namespace, new) in [
            ("private", entries.replace("laptop", "wsl")),
            (
                "team",
                format!("{entries}  - namespace: team\n    address: a\n    profile: wsl\n"),
            ),
        ] {
            assert_eq!(
                with_entry(entries, &entry(namespace, "a", "wsl")),
                Some(format!("defaultNamespace: private\n{new}"))
            );
        }
    }

    #[test]
    fn the_choice_about_signatures_changes_only_its_own_value_or_adds_one_line() {
        let without = "# mine\ndefaultNamespace: a # local\nrepositories: []\n";
        let with =
            "# mine\ndefaultNamespace: a # local\ninsecureSkipSignatureVerify: true\nrepositories: []\n";
        let written = "insecureSkipSignatureVerify: true # not yet\ndefaultNamespace: a\n";
        let on_one_line = "{defaultNamespace: a}\n";

        for (text, is_skipped, expected) in [
            (without, false, Some(without.to_string())),
            (without, true, Some(with.to_string())),
            (with, true, Some(with.to_string())),
            (written, false, Some(written.replace("true", "false"))),
            (on_one_line, false, Some(on_one_line.to_string())),
            (on_one_line, true, None),
        ] {
            assert_eq!(
                with_skipped_signatures(text, is_skipped),
                expected,
                "{text}"
            );
        }
    }

    #[test]
    fn only_an_ssh_address_may_contain_a_user_and_no_address_a_password() {
        for address in [
            "git@github.com:you/setup.git",
            "ssh://git@github.com/you/setup.git",
            "git+ssh://git@github.com/you/setup.git",
            "https://github.com/you/setup.git",
            "https://example.com:8443/%40you/setup.git",
            "https://[::1]:8443/you/setup.git",
            "/home/you/a@b",
        ] {
            assert!(!has_a_user_or_a_password(address), "{address}");
        }

        for address in [
            "https://token@github.com/you/setup.git",
            "https://github.com/you/setup.git?private_token=token",
            "https://github.com/you/setup.git#token",
            "https://user:password@github.com/you/setup.git",
            "http://a@b@github.com",
            "https://user:pass/word@github.com/you/setup.git",
            "https://user:12/34@github.com/you/setup.git",
            "ssh://git:password@github.com/you/setup.git",
        ] {
            assert!(has_a_user_or_a_password(address), "{address}");
        }
    }

    #[test]
    fn a_changed_value_keeps_every_other_character() {
        let changed = with_entry(TWO, &entry("team", "git@c:d.git", "linux"));
        let expected = TWO
            .replace("\"git@a:é/b.git\"", "git@c:d.git")
            .replace("'wsl'", "linux");

        assert_eq!(changed, Some(expected));
    }

    #[test]
    fn a_new_repository_stands_behind_the_last_one_with_the_same_indentation() {
        let added = "    - namespace: 'no'\n      address: '1'\n      profile: 'it''s'\n";
        let expected = TWO.replace("# end\n", &format!("{added}# end\n"));

        assert_eq!(with_entry(TWO, &entry("no", "1", "it's")), Some(expected));
    }

    #[test]
    fn a_file_in_another_form_is_never_changed() {
        for text in [
            "defaultNamespace: a\nrepositories: []\n",
            "defaultNamespace: a\nrepositories:\n",
            "repositories: a\n",
        ] {
            assert_eq!(
                with_entry(text, &entry("private", "a", "b")),
                None,
                "{text}"
            );
        }
    }
}
