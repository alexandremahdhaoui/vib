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

use std::collections::{BTreeSet, HashSet};
use std::slice::from_ref;

use rust_lsp_common::types::document::Place;

use super::bash_mistakes::turns_on_extglob;
use super::cloned_directory::{mistake_in_address, mistake_in_path};
use super::cron_schedule::mistake_in_schedule;
use super::near_word::suggestion;
use super::resource_text::{Entry, Reference, Resource, Spec, Template, Word};
use super::shell_text::{double_quoted, filled_template, open_function_body};
use super::written_resource::{doc_set_in_a_profile, group_of, same_name, WrittenResource, KINDS};

pub const SYSTEM_NAMESPACE: &str = "vib-system";

const SIGNS_IN_COMMAND_NAMES: &str = "_ - . , + : @ % ^ ! ~";

const KINDS_IN_PROFILES: [&str; 4] = ["CronJob", "ForgeWorkspace", "Repository", "Set"];

const MISSING_NAME: &str = "missing name, expected NAME: VALUE";

const KEYWORDS_OF_BASH: [&str; 22] = [
    "!", "[[", "]]", "case", "coproc", "do", "done", "elif", "else", "esac", "fi", "for",
    "function", "if", "in", "select", "then", "time", "until", "while", "{", "}",
];

const READONLY_VARIABLES: [&str; 6] = [
    "BASHOPTS",
    "BASH_VERSINFO",
    "EUID",
    "PPID",
    "SHELLOPTS",
    "UID",
];

pub const BUILT_IN_RESOLVERS: [(&str, &str, &[&str]); 5] = [
    ("alias", "alias %s=%l", &["key", "value"]),
    ("environment", "%s=%q", &["key", "value"]),
    (
        "environment-exported",
        "%s=%q\nexport %s",
        &["key", "value", "key"],
    ),
    ("function", "function %s() {\n%s\n}", &["key", "value"]),
    ("plain", "%s", &["key"]),
];

#[derive(Debug, PartialEq)]
pub struct Mistake {
    pub line: i64,
    pub column: i64,
    pub end_column: i64,
    pub rule: &'static str,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DefinedName {
    pub set: String,
    pub kind: &'static str,
    pub name: String,
    pub line: i64,
    pub column: i64,
    pub end_column: i64,
}

#[derive(Debug)]
pub struct SetWithFiles<'a> {
    pub directory: String,
    name: &'a Word,
    scripts: Option<&'a [Word]>,
}

pub fn defined_names_in(resources: &[Resource]) -> Vec<DefinedName> {
    resources.iter().flat_map(names_of).collect()
}

fn names_of(resource: &Resource) -> Vec<DefinedName> {
    let spec = &resource.spec;
    let resolver = spec.resolver_ref.as_ref();
    let Some(kind) = resolver.and_then(Reference::kind_of_names) else {
        return Vec::new();
    };

    let set = resource.name.as_ref();
    let set = set.map(|name| name.value.clone()).unwrap_or_default();
    let pairs = spec.key_values.iter().flat_map(|entry| &entry.pairs);
    let pairs = pairs.map(|(name, _)| name);

    spec.arbitrary_keys
        .iter()
        .chain(pairs)
        .map(|name| {
            let place = mistake_at(name, "", String::new());

            DefinedName {
                set: set.clone(),
                kind,
                name: name.value.clone(),
                line: place.line,
                column: place.column,
                end_column: place.end_column,
            }
        })
        .collect()
}

pub fn sets_with_files_in(resources: &[Resource]) -> Vec<SetWithFiles<'_>> {
    let sets = resources.iter().filter_map(|resource| {
        let name = resource.name.as_ref()?;
        let (directory, scripts) = match resource.kind.as_str() {
            "DocSet" => ("docs", None),
            "FileSet" => ("files", None),
            "ScriptSet" => ("scripts", Some(resource.spec.scripts.as_slice())),
            _ => return None,
        };

        Some(SetWithFiles {
            directory: format!("{directory}/{}", name.value),
            name,
            scripts,
        })
    });

    sets.collect()
}

impl SetWithFiles<'_> {
    pub fn mistakes(&self, files: &[&str]) -> Vec<Mistake> {
        let directory = &self.directory;

        let Some(scripts) = &self.scripts else {
            let message = format!("cannot find any file in {directory}");
            let missing = files
                .is_empty()
                .then(|| mistake_at(self.name, "missing-file", message));

            return missing.into_iter().collect();
        };

        let is_refused_by_the_schema = |name: &str| name.contains('/');
        let missing = scripts
            .iter()
            .filter(|script| !is_refused_by_the_schema(&script.value))
            .filter(|script| !files.contains(&script.value.as_str()))
            .map(|script| {
                let message = format!("cannot find the script {directory}/{}", script.value);

                mistake_at(script, "missing-file", message)
            });
        let unlisted = files
            .iter()
            .filter(|file| scripts.iter().all(|script| script.value != **file))
            .map(|file| {
                let message = format!("missing script \"{file}\", add its name and description or move {directory}/{file} to another directory");

                mistake_at(self.name, "missing-script", message)
            });

        missing.chain(unlisted).collect()
    }
}

pub fn may_define_a_name_of(resources: &[Resource], text: &str) -> bool {
    let may_write_a_name_with_escapes = text.contains('\\');
    let defines = |kind: &str, name: &Word| text.contains(&name.value) && text.contains(kind);
    let is_defined_here = |kind: &str, reference: &Reference| {
        reference.namespace.is_none() && defines(kind, &reference.name)
    };

    may_write_a_name_with_escapes
        || resources.iter().any(|resource| {
            let Resource {
                kind, name, spec, ..
            } = resource;
            let is_listed_in_profiles = group_of(&kind.to_lowercase()) == "set";
            let kinds: &[&str] = if is_listed_in_profiles {
                &KINDS_IN_PROFILES
            } else {
                &[kind.as_str()]
            };

            name.iter()
                .any(|name| kinds.iter().any(|kind| defines(kind, name)))
                || spec.refs.iter().any(|used| {
                    KINDS_IN_PROFILES
                        .iter()
                        .any(|kind| is_defined_here(kind, used))
                })
                || spec
                    .resolver_ref
                    .iter()
                    .any(|used| is_defined_here("Resolver", used))
        })
}

pub fn repeated_names(
    resources: &[Resource],
    path: &str,
    written: &[WrittenResource],
) -> Vec<Mistake> {
    let own_start = written.iter().position(|own| own.path == path);
    let named = resources
        .iter()
        .filter_map(|resource| Some((resource.kind.to_lowercase(), resource.name.as_ref()?)));

    named
        .enumerate()
        .filter_map(|(index, (kind, name))| {
            let position = own_start.unwrap_or_default() + index;
            let earlier = written.iter().take(position).find(|earlier| {
                !kind.is_empty()
                    && group_of(&earlier.kind) == group_of(&kind)
                    && earlier.name == name.value
            })?;
            let message = same_name(&kind, &name.value, &earlier.kind, &earlier.path);

            Some(mistake_at(name, "repeated-name", message))
        })
        .collect()
}

pub fn unknown_names(resources: &[Resource], written: &[WrittenResource]) -> Vec<Mistake> {
    let unknown_names_of = |resource: &Resource| {
        let spec = &resource.spec;
        let sets = spec.refs.iter().map(|reference| ("set", reference));
        let resolvers = spec.resolver_ref.iter().map(|used| ("resolver", used));

        sets.chain(resolvers)
            .filter_map(|(group, reference)| unknown_name(group, reference, written))
            .collect::<Vec<Mistake>>()
    };

    resources.iter().flat_map(unknown_names_of).collect()
}

fn unknown_name(
    group: &str,
    reference: &Reference,
    written: &[WrittenResource],
) -> Option<Mistake> {
    let name = &reference.name;
    let of_the_group = || {
        written
            .iter()
            .filter(|resource| group_of(&resource.kind) == group)
    };
    let found = of_the_group().find(|resource| resource.name == name.value);

    match found {
        _ if reference.namespace.is_some() => return None,
        Some(set) if set.kind == "docset" => {
            let message = doc_set_in_a_profile(&name.value);

            return Some(mistake_at(name, "doc-set-in-profile", message));
        }
        Some(_) => return None,
        None => {}
    }

    let known: BTreeSet<&str> = of_the_group()
        .map(|resource| resource.name.as_str())
        .collect();
    let suggestion = suggestion(&name.value, known);
    let message = format!("cannot find {group} \"{}\"{suggestion}", name.value);

    Some(mistake_at(name, "unknown-name", message))
}

pub fn mistakes_in(resources: &[Resource]) -> Vec<Mistake> {
    let mut found: Vec<Mistake> = resources
        .iter()
        .flat_map(|resource| {
            let mut found = mistakes_of(&resource.spec);
            found.extend(reserved_name(resource));
            found.extend(resource.namespace.iter().map(written_namespace));

            found
        })
        .collect();

    found.sort_by_key(|mistake| (mistake.line, mistake.column));

    found
}

impl Mistake {
    pub fn is_at(&self, word: &Word) -> bool {
        let other = mistake_at(word, self.rule, String::new());

        (self.line, self.column) == (other.line, other.column)
    }
}

pub fn shell_code_in(resources: &[Resource]) -> impl Iterator<Item = &Word> {
    resources.iter().flat_map(|resource| {
        let entries = resource
            .spec
            .key_values
            .iter()
            .flat_map(|entry| &entry.pairs);

        let codes: Vec<&Word> = match built_in_resolver_of(resource) {
            "function" => entries.map(|(_, body)| body).collect(),
            "plain" => resource
                .spec
                .arbitrary_keys
                .iter()
                .chain(entries.map(|(code, _)| code))
                .collect(),
            _ => Vec::new(),
        };

        codes
    })
}

fn built_in_resolver_of(resource: &Resource) -> &str {
    resource
        .spec
        .resolver_ref
        .as_ref()
        .filter(|resolver| resolver.is_built_in())
        .map_or("", |resolver| resolver.name.value.as_str())
}

pub fn shell_code_after_extglob<'a>(own: &'a [Resource], all: &[Resource]) -> Vec<&'a Word> {
    let mut found = Vec::new();

    for resource in own {
        let mut is_on = every_profile_turns_on_extglob_before(resource, all);

        for code in shell_code_in(from_ref(resource)) {
            if is_on {
                found.push(code);
            }

            is_on |= command_turns_on_extglob(resource, code);
        }
    }

    found
}

fn every_profile_turns_on_extglob_before(set: &Resource, all: &[Resource]) -> bool {
    let name_of = |resource: &Resource| resource.name.as_ref().map(|name| name.value.clone());
    let turns_it_on = |name: &str| {
        all.iter()
            .filter(|other| name_of(other).as_deref() == Some(name))
            .any(|other| {
                shell_code_in(from_ref(other)).any(|code| command_turns_on_extglob(other, code))
            })
    };
    let Some(name) = name_of(set) else {
        return false;
    };

    all.iter()
        .filter(|profile| profile.kind == "Profile")
        .filter_map(|profile| {
            let refs = &profile.spec.refs;
            let position = refs.iter().position(|used| used.name.value == name)?;

            Some(&refs[..position])
        })
        .all(|earlier| earlier.iter().any(|used| turns_it_on(&used.name.value)))
}

fn command_turns_on_extglob(resource: &Resource, code: &Word) -> bool {
    built_in_resolver_of(resource) == "plain" && turns_on_extglob(&code.value)
}

pub fn invalid_shell_code(code: &Word, reason: &str) -> Mistake {
    mistake_at(code, "shell-code", format!("invalid shell code, {reason}"))
}

fn reserved_name(resource: &Resource) -> Option<Mistake> {
    let name = resource.name.as_ref()?;
    let is_a_kind = KINDS.contains(&name.value.as_str());

    (resource.kind.ends_with("Set") && is_a_kind).then(|| {
        let message = format!(
            "cannot use the name \"{}\" for a set, because it is the name of a kind",
            name.value
        );

        mistake_at(name, "reserved-name", message)
    })
}

fn written_namespace(namespace: &Word) -> Mistake {
    let message = format!(
        "cannot use namespace \"{}\" here: remove \"namespace\", because a resource always belongs to the repository of its file",
        namespace.value
    );

    mistake_at(namespace, "other-namespace", message)
}

fn mistakes_of(spec: &Spec) -> Vec<Mistake> {
    let resolver = spec.resolver_ref.as_ref();
    let built_in = resolver.filter(|reference| reference.is_built_in());
    let other = resolver.filter(|reference| !reference.is_built_in());

    let sets = spec
        .refs
        .iter()
        .map(|reference| (reference.written_namespace(), &reference.name));
    let scripts = spec.scripts.iter().map(|script| (None, script));

    let mut found = repeated("repeated-set", "set", sets);
    found.extend(repeated("repeated-script", "script", scripts));
    found.extend(spec.refs.iter().chain(other).filter_map(unread_namespace));
    found.extend(spec.schedule.iter().filter_map(wrong_schedule));
    found.extend(spec.address.iter().filter_map(|address| {
        let message = mistake_in_address(&address.value)?;

        Some(mistake_at(address, "address", message))
    }));
    found.extend(spec.path.iter().filter_map(|path| {
        let message = mistake_in_path(&path.value)?;

        Some(mistake_at(path, "path", message))
    }));
    found.extend(spec.shell_file.iter().filter_map(wrong_shell_file));
    found.extend(spec.fmt.iter().filter_map(wrong_template));
    found.extend(spec.key_values.iter().filter_map(wrong_number_of_names));

    if let Some(reference) = built_in {
        found.extend(unknown_resolver(&reference.name));
        found.extend(
            spec.arbitrary_keys
                .iter()
                .filter_map(|name| wrong_entry(&reference.name.value, name, None)),
        );

        let entries = spec.key_values.iter().flat_map(|entry| &entry.pairs);
        found.extend(
            entries
                .filter_map(|(name, value)| wrong_entry(&reference.name.value, name, Some(value))),
        );
    }

    found
}

impl Reference {
    fn is_built_in(&self) -> bool {
        self.written_namespace() == Some(SYSTEM_NAMESPACE)
    }

    fn kind_of_names(&self) -> Option<&'static str> {
        match self.name.value.as_str() {
            _ if !self.is_built_in() => None,
            "alias" => Some("alias"),
            "function" => Some("function"),
            "environment" | "environment-exported" => Some("variable"),
            _ => None,
        }
    }

    fn written_namespace(&self) -> Option<&str> {
        self.namespace
            .as_ref()
            .map(|namespace| namespace.value.as_str())
    }
}

fn unread_namespace(reference: &Reference) -> Option<Mistake> {
    let namespace = reference.namespace.as_ref()?;
    let message = format!(
        "cannot use namespace \"{}\" here: remove \"namespace\" to use a resource of this repository",
        namespace.value
    );

    Some(mistake_at(namespace, "other-namespace", message))
}

fn repeated<'a>(
    rule: &'static str,
    what: &str,
    listed: impl Iterator<Item = (Option<&'a str>, &'a Word)>,
) -> Vec<Mistake> {
    let mut seen = HashSet::new();

    listed
        .filter(|(namespace, name)| !seen.insert((*namespace, &name.value)))
        .map(|(_, name)| {
            mistake_at(
                name,
                rule,
                format!("{what} \"{}\" is listed twice", name.value),
            )
        })
        .collect()
}

pub fn unknown_scripts(resources: &[Resource], all: &[&Resource]) -> Vec<Mistake> {
    let named = |kind: &'static str| {
        let of_the_kind = all.iter().filter(move |resource| resource.kind == kind);

        of_the_kind.filter_map(|resource| Some((resource.name.as_ref()?.value.as_str(), *resource)))
    };
    let sets: Vec<(&str, &Resource)> = named("ScriptSet").collect();
    let lists = |profile: &Resource, name: &str| {
        profile.spec.refs.iter().any(|used| used.name.value == name)
    };
    let mistake_of = |job: &Resource| {
        let script = job.spec.script.as_ref()?;
        let name = &job.name.as_ref()?.value;
        let with_the_script: Vec<&str> = sets
            .iter()
            .filter(|(_, set)| set.spec.scripts.iter().any(|one| one.value == script.value))
            .map(|(set, _)| *set)
            .collect();

        let Some(set) = with_the_script.first() else {
            let known = sets.iter().flat_map(|(_, set)| &set.spec.scripts);
            let suggestion = suggestion(&script.value, known.map(|one| one.value.as_str()));
            let message = format!("cannot find script \"{}\"{suggestion}", script.value);

            return Some(mistake_at(script, "unknown-name", message));
        };
        let (profile, _) = named("Profile").find(|(_, profile)| {
            lists(profile, name) && !with_the_script.iter().any(|set| lists(profile, set))
        })?;
        let message = format!(
            "the profile \"{profile}\" does not install script \"{}\", add the script set \"{set}\" to its refs",
            script.value
        );

        Some(mistake_at(script, "missing-script", message))
    };

    resources
        .iter()
        .filter(|resource| resource.kind == "CronJob")
        .filter_map(mistake_of)
        .collect()
}

fn wrong_schedule(schedule: &Word) -> Option<Mistake> {
    let message = mistake_in_schedule(&schedule.value)?;

    Some(mistake_at(schedule, "schedule", message))
}

fn wrong_shell_file(path: &Word) -> Option<Mistake> {
    let message = if path.value == ".profile" {
        "cannot use .profile, because the login also reads it with dash, use .bashrc or .zshrc"
    } else if path.value.split('/').any(|part| part == "..") {
        "cannot use .. in shellFile, write the path from your home directory"
    } else {
        return None;
    };

    Some(mistake_at(path, "shell-file", message.to_string()))
}

fn wrong_template(template: &Template) -> Option<Mistake> {
    let arguments: Vec<&str> = template.arguments.iter().map(String::as_str).collect();
    let reason = filled_template(&template.template.value, &arguments).err()?;

    Some(mistake_at(&template.template, "template", reason))
}

fn wrong_number_of_names(entry: &Entry) -> Option<Mistake> {
    let names: Vec<&Word> = entry.pairs.iter().map(|(name, _)| name).collect();

    match names.as_slice() {
        [] => {
            let message = MISSING_NAME.to_string();

            Some(mistake(entry.place, "names-in-entry", message))
        }
        [_] => None,
        [_, second, ..] => {
            let all: Vec<String> = names
                .iter()
                .map(|name| format!("\"{}\"", name.value))
                .collect();
            let message = format!(
                "{} must be separate list items, add a dash before {}",
                listed(&all, "and"),
                listed(&all[1..], "and")
            );

            Some(mistake_at(second, "names-in-entry", message))
        }
    }
}

fn unknown_resolver(name: &Word) -> Option<Mistake> {
    let known = BUILT_IN_RESOLVERS.map(|(known, _, _)| known.to_string());
    let message = format!(
        "unknown resolver \"{}\", expected {}",
        name.value,
        listed(&known, "or")
    );

    (!known.contains(&name.value)).then(|| mistake_at(name, "unknown-resolver", message))
}

fn listed(words: &[String], last: &str) -> String {
    match words {
        [before @ .., end] if !before.is_empty() => format!("{} {last} {end}", before.join(", ")),
        _ => words.concat(),
    }
}

fn wrong_entry(resolver: &str, name: &Word, value: Option<&Word>) -> Option<Mistake> {
    let written = name.value.as_str();
    let text = value.map_or("", |value| value.value.as_str());

    match resolver {
        "alias" | "function" | "environment" | "environment-exported" if written.is_empty() => {
            Some(mistake_at(name, "missing-name", MISSING_NAME.to_string()))
        }
        "alias" if KEYWORDS_OF_BASH.contains(&written) => Some(mistake_at(
            name,
            "reserved-name",
            format!("cannot use the alias name \"{written}\", because it is a keyword of bash"),
        )),
        "alias" | "function" if written == "alias" => Some(mistake_at(
            name,
            "reserved-name",
            format!("cannot use the {resolver} name \"alias\", because it would hide the command that defines the next aliases"),
        )),
        "alias" | "function" if !is_command_name(written) => Some(mistake_at(
            name,
            "command-name",
            format!("invalid {resolver} name \"{written}\": only letters, digits and {SIGNS_IN_COMMAND_NAMES} are allowed, and it cannot start with -"),
        )),
        "alias" if text.is_empty() => Some(mistake_at(
            name,
            "missing-value",
            format!("alias \"{written}\" is empty and would hide the {written} command"),
        )),
        "function" if has_no_command(text) => Some(mistake_at(
            name,
            "missing-value",
            format!("function \"{written}\" is empty, which is a syntax error in bash"),
        )),
        "function" => {
            let reason = open_function_body(text)?;

            Some(mistake_at(value?, "open-command", reason))
        }
        "plain" if !text.is_empty() => Some(mistake_at(
            name,
            "useless-value",
            "the \"plain\" resolver ignores values, move this entry to arbitraryKeys".to_string(),
        )),
        "environment" | "environment-exported" if !is_variable_name(written) => Some(mistake_at(
            name,
            "variable-name",
            format!("invalid variable name \"{written}\": only letters, digits and _ are allowed, and it cannot start with a digit"),
        )),
        "environment" | "environment-exported" if READONLY_VARIABLES.contains(&written) => Some(mistake_at(
            name,
            "variable-name",
            format!("{written} is a read-only variable in bash"),
        )),
        "environment" | "environment-exported" => {
            let reason = double_quoted(text).err()?;

            Some(mistake_at(value?, "open-command", reason))
        }
        _ => None,
    }
}

fn has_no_command(body: &str) -> bool {
    body.lines()
        .map(str::trim)
        .all(|line| line.is_empty() || line.starts_with('#'))
}

fn is_command_name(name: &str) -> bool {
    let is_sign = |letter: char| {
        SIGNS_IN_COMMAND_NAMES
            .split(' ')
            .any(|sign| sign.starts_with(letter))
    };

    name.chars()
        .all(|letter| letter.is_alphanumeric() || is_sign(letter))
        && !name.starts_with('-')
}

fn is_variable_name(name: &str) -> bool {
    let is_letter = |letter: char| letter.is_ascii_alphanumeric() || letter == '_';

    name.chars().all(is_letter) && name.starts_with(|first: char| !first.is_ascii_digit())
}

pub(super) fn mistake_at(word: &Word, rule: &'static str, message: String) -> Mistake {
    mistake(word.place, rule, message)
}

fn mistake(place: Place, rule: &'static str, message: String) -> Mistake {
    let number = |number: usize| i64::try_from(number).unwrap_or(i64::MAX);

    Mistake {
        line: number(place.line),
        column: number(place.column),
        end_column: number(place.end_column),
        rule,
        message,
    }
}

#[cfg(test)]
mod tests {
    use super::super::resource_text::read;
    use super::*;

    fn set(resolver: &str, entries: &str) -> String {
        format!("kind: ExpressionSet\nspec:\n  resolverRef:\n    name: {resolver}\n    namespace: vib-system\n{entries}")
    }

    fn places_and_messages(text: &str) -> Vec<String> {
        mistakes_in(&read(text).resources)
            .iter()
            .map(|found| {
                format!(
                    "{}:{}-{} {}: {}",
                    found.line, found.column, found.end_column, found.rule, found.message
                )
            })
            .collect()
    }

    #[test]
    fn a_defined_name_has_the_kind_of_its_built_in_resolver_and_its_place() {
        let entries = "  arbitraryKeys:\n    - EMPTY\n  keyValues:\n    - FULL: text\n";

        for (resolver, kind) in [
            ("alias", "alias"),
            ("function", "function"),
            ("environment", "variable"),
            ("environment-exported", "variable"),
        ] {
            let text = format!("metadata:\n  name: shell\n{}", set(resolver, entries));
            let name = |name: &str, line, end_column| DefinedName {
                set: "shell".to_string(),
                kind,
                name: name.to_string(),
                line,
                column: 7,
                end_column,
            };

            assert_eq!(
                defined_names_in(&read(&text).resources),
                [name("EMPTY", 9, 12), name("FULL", 11, 11)]
            );
        }
    }

    #[test]
    fn a_plain_text_and_the_names_of_an_own_resolver_have_no_known_kind() {
        let entries = "  arbitraryKeys:\n    - set -o vi\n";
        let own = "kind: ExpressionSet\nspec:\n  resolverRef:\n    name: alias\n  keyValues:\n    - k: kubectl\n";

        for text in [&set("plain", entries), own] {
            assert_eq!(defined_names_in(&read(text).resources), [], "{text}");
        }
    }

    #[test]
    fn only_a_text_that_cannot_define_a_wanted_name_is_skipped() {
        let profile = "kind: Profile\nmetadata:\n  name: laptop\nspec:\n  refs:\n    - name: git\n";
        let set = "kind: ExpressionSet\nmetadata:\n  name: tools\nspec:\n  resolverRef:\n    name: fish\n";
        let built_in = "kind: ExpressionSet\nmetadata:\n  name: tools\nspec:\n  resolverRef:\n    name: alias\n    namespace: vib-system\n";

        for (own, other, expected) in [
            (profile, "kind: FileSet\nmetadata: {name: git}\n", true),
            (
                profile,
                "\"kind\": \"FileS\\u0065t\"\nmetadata:\n  name: \"g\\u0069t\"\n",
                true,
            ),
            (profile, "kind: Profile\nmetadata:\n  name: laptop\n", true),
            (profile, "kind: FileSet\nmetadata:\n  name: tools\n", false),
            (profile, "kind: Resolver\nmetadata:\n  name: git\n", false),
            (set, "kind: ScriptSet\nmetadata:\n  name: tools\n", true),
            (set, "kind: Resolver\nmetadata:\n  name: fish\n", true),
            (
                built_in,
                "kind: Resolver\nmetadata:\n  name: alias\n",
                false,
            ),
        ] {
            assert_eq!(
                may_define_a_name_of(&read(own).resources, other),
                expected,
                "{other}"
            );
        }
    }

    #[test]
    fn a_correct_resource_has_no_mistake() {
        for text in [
            set("alias", "  keyValues:\n    - gs: git status\n    - gs: git status -s\n"),
            set("environment", "  arbitraryKeys:\n    - EMPTY\n  keyValues:\n    - _A1: $(date)\n"),
            set("plain", "  arbitraryKeys:\n    - set -o vi\n  keyValues:\n    - set -o nounset: \"\"\n"),
            set("function", ""),
            set("function", "  keyValues:\n    - ..: |-\n        case $1 in\n          it) echo \"it's\";;\n        esac\n    - n: \"# a ' note\\necho\"\n"),
            set("alias", "  keyValues:\n    - ~: cd ~\n    - ...: cd ../..\n    - \"7\": echo\n"),
            "kind: Resolver\nspec:\n  type: fmt\n  fmt:\n    template: export %s=%l\n    fmtArguments:\n      - key\n      - value\n".to_string(),
            "kind: Profile\nspec:\n  refs:\n    - name: git\n    - name: tools\n".to_string(),
            "kind: ExpressionSet\nspec:\n  resolverRef:\n    name: fish\n".to_string(),
            "kind: ScriptSet\nspec:\n  scripts:\n    - name: morning\n    - name: spc\n".to_string(),
            "kind: FileSet\nspec:\n  comment: none\n  writable: true\n".to_string(),
        ] {
            assert_eq!(mistakes_in(&read(&text).resources), [], "{text}");
        }
    }

    #[test]
    fn each_mistake_names_its_place_and_its_repair() {
        for (text, want) in [
            (
                set("alias", "  keyValues:\n    - ga: git add\n      gb: git branch\n"),
                "8:7-9 names-in-entry: \"ga\" and \"gb\" must be separate list items, add a dash before \"gb\"",
            ),
            (
                set("alias", "  keyValues:\n    - ga: git add\n      gb: git branch\n      gd: git diff\n"),
                "8:7-9 names-in-entry: \"ga\", \"gb\" and \"gd\" must be separate list items, add a dash before \"gb\" and \"gd\"",
            ),
            (
                set("alias", "  keyValues:\n    - ~: cd ~\n    - ga: git add\n      gb: git branch\n"),
                "9:7-9 names-in-entry: \"ga\" and \"gb\" must be separate list items, add a dash before \"gb\"",
            ),
            (
                set("alias", "  keyValues:\n    - {}\n"),
                "6:3-12 names-in-entry: missing name, expected NAME: VALUE",
            ),
            (
                set("alias", "  arbitraryKeys:\n    - ls\n"),
                "7:7-9 missing-value: alias \"ls\" is empty and would hide the ls command",
            ),
            (
                set("function", "  keyValues:\n    - note: \"\"\n"),
                "7:7-11 missing-value: function \"note\" is empty, which is a syntax error in bash",
            ),
            (
                set("function", "  keyValues:\n    - note: \"# later\"\n"),
                "7:7-11 missing-value: function \"note\" is empty, which is a syntax error in bash",
            ),
            (
                set("function", "  keyValues:\n    - note: echo it's\n"),
                "7:13-22 open-command: unclosed quote or parenthesis",
            ),
            (
                set("function", "  keyValues:\n    - note: echo )\n"),
                "7:13-19 open-command: unexpected )",
            ),
            (
                set("function", "  keyValues:\n    - note: echo \\\n"),
                "7:13-19 open-command: the command cannot end with \\, bash would join the next line",
            ),
            (
                set("function", "  keyValues:\n    - a b: echo\n"),
                "7:7-10 command-name: invalid function name \"a b\": only letters, digits and _ - . , + : @ % ^ ! ~ are allowed, and it cannot start with -",
            ),
            (
                set("alias", "  keyValues:\n    - if: echo\n"),
                "7:7-9 reserved-name: cannot use the alias name \"if\", because it is a keyword of bash",
            ),
            (
                set("alias", "  keyValues:\n    - \"{\": echo\n"),
                "7:7-10 reserved-name: cannot use the alias name \"{\", because it is a keyword of bash",
            ),
            (
                set("alias", "  keyValues:\n    - alias: echo\n"),
                "7:7-12 reserved-name: cannot use the alias name \"alias\", because it would hide the command that defines the next aliases",
            ),
            (
                set("function", "  keyValues:\n    - alias: echo\n"),
                "7:7-12 reserved-name: cannot use the function name \"alias\", because it would hide the command that defines the next aliases",
            ),
            (
                set("alias", "  keyValues:\n    - x;echo hi: echo\n"),
                "7:7-16 command-name: invalid alias name \"x;echo hi\": only letters, digits and _ - . , + : @ % ^ ! ~ are allowed, and it cannot start with -",
            ),
            (
                set("alias", "  keyValues:\n    - \"\": echo\n"),
                "7:7-9 missing-name: missing name, expected NAME: VALUE",
            ),
            (
                set("environment", "  keyValues:\n    - UID: \"0\"\n"),
                "7:7-10 variable-name: UID is a read-only variable in bash",
            ),
            (
                set("environment", "  keyValues:\n    - A: it`s\n"),
                "7:10-14 open-command: missing closing `",
            ),
            (
                set("plain", "  keyValues:\n    - set -o vi: later\n"),
                "7:7-16 useless-value: the \"plain\" resolver ignores values, move this entry to arbitraryKeys",
            ),
            (
                set("environment-exported", "  keyValues:\n    - my-mode: debug\n"),
                "7:7-14 variable-name: invalid variable name \"my-mode\": only letters, digits and _ are allowed, and it cannot start with a digit",
            ),
            (
                set("environment", "  keyValues:\n    - NOW: $(date\n"),
                "7:12-18 open-command: missing closing ) for $(",
            ),
            (
                set("aliases", ""),
                "4:11-18 unknown-resolver: unknown resolver \"aliases\", expected alias, environment, environment-exported, function or plain",
            ),
            (
                "kind: Resolver\nspec:\n  type: fmt\n  fmt:\n    template: export %s=%d\n    fmtArguments:\n      - key\n      - value\n".to_string(),
                "5:15-27 template: unknown placeholder %d, expected %s, %q, %l or %%",
            ),
            (
                "kind: Profile\nspec:\n  refs:\n    - name: git\n    - name: tools\n    - name: git\n".to_string(),
                "6:13-16 repeated-set: set \"git\" is listed twice",
            ),
            (
                "kind: Profile\nspec:\n  shellFile: .profile\n  refs: []\n".to_string(),
                "3:14-22 shell-file: cannot use .profile, because the login also reads it with dash, use .bashrc or .zshrc",
            ),
            (
                "kind: Profile\nspec:\n  shellFile: ../.bashrc\n  refs: []\n".to_string(),
                "3:14-24 shell-file: cannot use .. in shellFile, write the path from your home directory",
            ),
            (
                "kind: ScriptSet\nspec:\n  scripts:\n    - name: morning\n    - name: spc\n    - name: morning\n".to_string(),
                "6:13-20 repeated-script: script \"morning\" is listed twice",
            ),
            (
                "kind: Profile\nspec:\n  refs:\n    - name: git\n    - name: git\n      namespace: team\n".to_string(),
                "6:18-22 other-namespace: cannot use namespace \"team\" here: remove \"namespace\" to use a resource of this repository",
            ),
            (
                "kind: ExpressionSet\nspec:\n  resolverRef:\n    name: fish\n    namespace: team\n".to_string(),
                "5:16-20 other-namespace: cannot use namespace \"team\" here: remove \"namespace\" to use a resource of this repository",
            ),
            (
                "kind: DocSet\nmetadata:\n  name: notes\n  namespace: team\n".to_string(),
                "4:14-18 other-namespace: cannot use namespace \"team\" here: remove \"namespace\", because a resource always belongs to the repository of its file",
            ),
        ] {
            assert_eq!(places_and_messages(&text), [want], "{text}");
        }
    }

    #[test]
    fn mistakes_of_several_documents_stand_in_the_order_of_the_lines() {
        let text = format!(
            "{}---\n{}",
            set("alias", "  arbitraryKeys:\n    - ls\n"),
            set("environment", "  arbitraryKeys:\n    - 1A\n    - my-mode\n")
        );

        let found = mistakes_in(&read(&text).resources);
        let lines: Vec<i64> = found.iter().map(|found| found.line).collect();

        assert_eq!(lines, [7, 15, 16]);
    }

    #[test]
    fn each_built_in_resolver_has_a_correct_template() {
        for (name, template, arguments) in BUILT_IN_RESOLVERS {
            assert!(filled_template(template, arguments).is_ok(), "{name}");
        }
    }
}
