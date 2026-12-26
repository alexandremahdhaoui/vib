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

use std::collections::{BTreeSet, HashMap, HashSet};

use serde::Deserialize;
use serde_saphyr::{Location, Spanned};

use super::shell_text::{double_quoted, filled_template, open_function_body};
use super::written_resource::{group_of, same_name, WrittenResource};

pub const SYSTEM_NAMESPACE: &str = "vib-system";

const SIGNS_IN_COMMAND_NAMES: &str = "_ - . , + : @ % ^ ! ~";

const MISSING_NAME: &str = "missing name, expected NAME: VALUE";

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
pub struct SetWithFiles {
    pub directory: String,
    name: Spanned<String>,
    scripts: Option<Vec<Spanned<String>>>,
}

#[derive(Deserialize)]
struct Resource {
    #[serde(default)]
    kind: String,
    #[serde(default)]
    metadata: Metadata,
    spec: Spec,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Metadata {
    name: Option<Spanned<String>>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Spec {
    resolver_ref: Option<Reference>,
    arbitrary_keys: Vec<Spanned<String>>,
    key_values: Vec<Spanned<HashMap<Spanned<String>, Spanned<String>>>>,
    refs: Vec<Reference>,
    fmt: Option<Template>,
    scripts: Vec<Script>,
    shell_file: Option<Spanned<String>>,
}

#[derive(Deserialize)]
struct Script {
    name: Spanned<String>,
}

#[derive(Deserialize)]
struct Reference {
    name: Spanned<String>,
    namespace: Option<Spanned<String>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Template {
    template: Spanned<String>,
    fmt_arguments: Vec<String>,
}

fn resources_in(text: &str) -> Result<Vec<Resource>, String> {
    let like_the_typed_reader = serde_saphyr::options! {
        budget: None,
        null_as_string: true,
        with_snippet: false,
    };

    serde_saphyr::from_multiple_with_options(text, like_the_typed_reader)
        .map_err(|error| error.to_string())
}

pub fn defined_names_in(text: &str) -> Result<Vec<DefinedName>, String> {
    let resources = resources_in(text)?;

    Ok(resources.iter().flat_map(names_of).collect())
}

fn names_of(resource: &Resource) -> Vec<DefinedName> {
    let spec = &resource.spec;
    let resolver = spec.resolver_ref.as_ref();
    let Some(kind) = resolver.and_then(Reference::kind_of_names) else {
        return Vec::new();
    };

    let set = resource.metadata.name.as_ref();
    let set = set.map(|name| name.value.clone()).unwrap_or_default();
    let pairs = spec.key_values.iter().flat_map(|entry| entry.value.keys());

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

pub fn sets_with_files_in(text: &str) -> Result<Vec<SetWithFiles>, String> {
    let sets = resources_in(text)?.into_iter().filter_map(|resource| {
        let name = resource.metadata.name?;
        let (directory, scripts) = match resource.kind.as_str() {
            "FileSet" => ("files", None),
            "ScriptSet" => {
                let scripts = resource.spec.scripts.into_iter();

                ("scripts", Some(scripts.map(|script| script.name).collect()))
            }
            _ => return None,
        };

        Some(SetWithFiles {
            directory: format!("{directory}/{}", name.value),
            name,
            scripts,
        })
    });

    Ok(sets.collect())
}

impl SetWithFiles {
    pub fn mistakes(&self, files: &[&str]) -> Vec<Mistake> {
        let directory = &self.directory;

        let Some(scripts) = &self.scripts else {
            let message = format!("cannot find any file in {directory}");
            let missing = files
                .is_empty()
                .then(|| mistake_at(&self.name, "missing-file", message));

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
                let message = format!("missing script \"{file}\", add its name and description or delete {directory}/{file}");

                mistake_at(&self.name, "missing-script", message)
            });

        missing.chain(unlisted).collect()
    }
}

pub fn mistakes_between_files(
    text: &str,
    path: &str,
    written: &[WrittenResource],
) -> Result<Vec<Mistake>, String> {
    let mut found = Vec::new();
    let mut own = written
        .iter()
        .enumerate()
        .filter(|(_, own)| own.path == path);

    for resource in &resources_in(text)? {
        let Some(name) = &resource.metadata.name else {
            continue;
        };
        let kind = resource.kind.to_lowercase();
        let position = own
            .find(|(_, own)| own.kind == kind && own.name == name.value)
            .map_or(0, |(position, _)| position);
        let earlier = written[..position].iter().find(|earlier| {
            group_of(&earlier.kind) == group_of(&kind) && earlier.name == name.value
        });

        found.extend(earlier.map(|earlier| {
            let message = same_name(&kind, &name.value, &earlier.kind, &earlier.path);

            mistake_at(name, "repeated-name", message)
        }));
        found.extend(
            resource
                .spec
                .refs
                .iter()
                .filter_map(|reference| unknown_name("set", reference, written)),
        );
        found.extend(
            resource
                .spec
                .resolver_ref
                .iter()
                .filter_map(|reference| unknown_name("resolver", reference, written)),
        );
    }

    Ok(found)
}

fn unknown_name(
    group: &str,
    reference: &Reference,
    written: &[WrittenResource],
) -> Option<Mistake> {
    let known: BTreeSet<&str> = written
        .iter()
        .filter(|resource| group_of(&resource.kind) == group)
        .map(|resource| resource.name.as_str())
        .collect();
    let name = &reference.name;

    if reference.namespace.is_some() || known.contains(name.value.as_str()) {
        return None;
    }

    let known: Vec<String> = known.into_iter().map(String::from).collect();
    let expected = match listed(&known, "or") {
        names if names.is_empty() => names,
        names => format!(", expected {names}"),
    };
    let message = format!("cannot find {group} \"{}\"{expected}", name.value);

    Some(mistake_at(name, "unknown-name", message))
}

pub fn mistakes_in(text: &str) -> Result<Vec<Mistake>, String> {
    let mut found: Vec<Mistake> = resources_in(text)?
        .iter()
        .flat_map(|resource| mistakes_of(&resource.spec))
        .collect();

    found.sort_by_key(|mistake| (mistake.line, mistake.column));

    Ok(found)
}

fn mistakes_of(spec: &Spec) -> Vec<Mistake> {
    let resolver = spec.resolver_ref.as_ref();
    let built_in = resolver.filter(|reference| reference.is_built_in());
    let other = resolver.filter(|reference| !reference.is_built_in());

    let sets = spec
        .refs
        .iter()
        .map(|reference| (reference.written_namespace(), &reference.name));
    let scripts = spec.scripts.iter().map(|script| (None, &script.name));

    let mut found = repeated("repeated-set", "set", sets);
    found.extend(repeated("repeated-script", "script", scripts));
    found.extend(spec.refs.iter().chain(other).filter_map(unread_namespace));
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

        let entries = spec.key_values.iter().flat_map(|entry| &entry.value);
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
    listed: impl Iterator<Item = (Option<&'a str>, &'a Spanned<String>)>,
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

fn wrong_shell_file(path: &Spanned<String>) -> Option<Mistake> {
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
    let arguments: Vec<&str> = template.fmt_arguments.iter().map(String::as_str).collect();
    let reason = filled_template(&template.template.value, &arguments).err()?;

    Some(mistake(template.template.referenced, 1, "template", reason))
}

fn wrong_number_of_names(
    entry: &Spanned<HashMap<Spanned<String>, Spanned<String>>>,
) -> Option<Mistake> {
    let mut names: Vec<&Spanned<String>> = entry.value.keys().collect();
    names.sort_by_key(|name| (name.referenced.line(), name.referenced.column()));

    match names.as_slice() {
        [] => {
            let message = MISSING_NAME.to_string();

            Some(mistake(entry.referenced, 1, "names-in-entry", message))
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

fn unknown_resolver(name: &Spanned<String>) -> Option<Mistake> {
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

fn wrong_entry(
    resolver: &str,
    name: &Spanned<String>,
    value: Option<&Spanned<String>>,
) -> Option<Mistake> {
    let written = name.value.as_str();
    let text = value.map_or("", |value| value.value.as_str());

    match resolver {
        "alias" | "function" | "environment" | "environment-exported" if written.is_empty() => {
            Some(mistake_at(name, "missing-name", MISSING_NAME.to_string()))
        }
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

            Some(mistake(value?.referenced, 1, "open-command", reason))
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

            Some(mistake(value?.referenced, 1, "open-command", reason))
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

pub(super) fn mistake_at(name: &Spanned<String>, rule: &'static str, message: String) -> Mistake {
    mistake(name.referenced, name.value.chars().count(), rule, message)
}

fn mistake(place: Location, length: usize, rule: &'static str, message: String) -> Mistake {
    let number = |number: u64| i64::try_from(number).unwrap_or(i64::MAX);
    let column = number(place.column());

    Mistake {
        line: number(place.line()),
        column,
        end_column: column.saturating_add(i64::try_from(length).unwrap_or(1)),
        rule,
        message,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(resolver: &str, entries: &str) -> String {
        format!("kind: ExpressionSet\nspec:\n  resolverRef:\n    name: {resolver}\n    namespace: vib-system\n{entries}")
    }

    fn places_and_messages(text: &str) -> Vec<String> {
        mistakes_in(text)
            .expect("the text holds resources")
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
                defined_names_in(&text),
                Ok(vec![name("EMPTY", 9, 12), name("FULL", 11, 11)])
            );
        }
    }

    #[test]
    fn a_plain_text_and_the_names_of_an_own_resolver_have_no_known_kind() {
        let entries = "  arbitraryKeys:\n    - set -o vi\n";
        let own = "kind: ExpressionSet\nspec:\n  resolverRef:\n    name: alias\n  keyValues:\n    - k: kubectl\n";

        assert_eq!(defined_names_in(&set("plain", entries)), Ok(Vec::new()));
        assert_eq!(defined_names_in(own), Ok(Vec::new()));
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
            assert_eq!(mistakes_in(&text), Ok(Vec::new()), "{text}");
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
                "7:7-8 names-in-entry: missing name, expected NAME: VALUE",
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
                "7:13-14 open-command: unclosed quote or parenthesis",
            ),
            (
                set("function", "  keyValues:\n    - note: echo )\n"),
                "7:13-14 open-command: unexpected )",
            ),
            (
                set("function", "  keyValues:\n    - note: echo \\\n"),
                "7:13-14 open-command: the command cannot end with \\, bash would join the next line",
            ),
            (
                set("function", "  keyValues:\n    - a b: echo\n"),
                "7:7-10 command-name: invalid function name \"a b\": only letters, digits and _ - . , + : @ % ^ ! ~ are allowed, and it cannot start with -",
            ),
            (
                set("alias", "  keyValues:\n    - x;echo hi: echo\n"),
                "7:7-16 command-name: invalid alias name \"x;echo hi\": only letters, digits and _ - . , + : @ % ^ ! ~ are allowed, and it cannot start with -",
            ),
            (
                set("alias", "  keyValues:\n    - \"\": echo\n"),
                "7:7-7 missing-name: missing name, expected NAME: VALUE",
            ),
            (
                set("environment", "  keyValues:\n    - UID: \"0\"\n"),
                "7:7-10 variable-name: UID is a read-only variable in bash",
            ),
            (
                set("environment", "  keyValues:\n    - A: it`s\n"),
                "7:10-11 open-command: missing closing `",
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
                "7:12-13 open-command: missing closing ) for $(",
            ),
            (
                set("aliases", ""),
                "4:11-18 unknown-resolver: unknown resolver \"aliases\", expected alias, environment, environment-exported, function or plain",
            ),
            (
                "kind: Resolver\nspec:\n  type: fmt\n  fmt:\n    template: export %s=%d\n    fmtArguments:\n      - key\n      - value\n".to_string(),
                "5:15-16 template: unknown placeholder %d, expected %s, %q, %l or %%",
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

        let found = mistakes_in(&text).expect("the text holds resources");
        let lines: Vec<i64> = found.iter().map(|found| found.line).collect();

        assert_eq!(lines, [7, 15, 16]);
    }

    #[test]
    fn a_text_that_nobody_can_read_is_an_error_and_never_a_text_without_mistakes() {
        assert_eq!(mistakes_in(""), Ok(Vec::new()));

        for text in [
            "kind: [",
            "kind: Profile\n",
            "kind: Profile\nspec:\n  refs: git\n",
        ] {
            assert!(mistakes_in(text).is_err(), "{text}");
        }
    }

    #[test]
    fn each_built_in_resolver_has_a_correct_template() {
        for (name, template, arguments) in BUILT_IN_RESOLVERS {
            assert!(filled_template(template, arguments).is_ok(), "{name}");
        }
    }
}
