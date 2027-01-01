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

use std::collections::BTreeMap;
use std::iter;
use std::sync::Arc;

use crate::controller::{
    ControllerError, ValidationControllerImpl, ValidationMethods, ValidationPorts,
};
use crate::types::document::Document;
use crate::types::finding::Finding;
use crate::types::repository::Repository;
use crate::types::resource::Resource;
use crate::types::run::{ProgramOutput, ReadProgramOutput, ReadTypedDocuments, TypedDocument};
use crate::types::severity::Severity;
use crate::util::bash_mistakes::{
    mistakes_printed_by, ADVICE_FOR_EXTGLOB, FIRST_MISTAKE_OF_EACH_CODE, WITHOUT_EXTGLOB,
    WITH_EXTGLOB,
};
use crate::util::config_text::mistakes_in_config;
use crate::util::installed_file::source_in;
use crate::util::resource_mistakes::{
    defined_names_in, invalid_shell_code, may_define_a_name_of, mistakes_in, repeated_names,
    sets_with_files_in, shell_code_after_extglob, shell_code_in, unknown_names, unknown_scripts,
    DefinedName, Mistake,
};
use crate::util::resource_text::{read, Resource as ResourceInText, ResourceText, Word};
use crate::util::written_resource::{resources_written_in, WrittenResource};

const READ_FILES: &str = r#"[ -d "$1" ] || exit 0
cd "$1" && find . \( -name '*.yaml' -o -name '*.yml' \) ! -type d -exec sh -c '
  LC_ALL=C grep -aH --null "" "$@" || [ $? = 1 ]
' sh {} +"#;

const LIST_FILES: &str = r#"[ -d "$1" ] || exit 0
cd "$1" && find . ! -type d"#;

#[derive(Clone)]
struct UsedName<'a> {
    position: usize,
    repository: &'a Repository,
    path: String,
    text: Arc<str>,
    defined: DefinedName,
}

impl ValidationMethods for ValidationControllerImpl {
    fn find_overridden_names(
        &self,
        ports: &ValidationPorts,
        input: Document,
    ) -> Result<Vec<Finding>, ControllerError> {
        let is_in_a_repository = input
            .repositories
            .iter()
            .any(|entry| input.path.contains(&format!("/{}/", entry.namespace)));
        let own = defined_names_in(&read(&input.text).resources);
        let has_another_repository = input.repositories.len() > 1;

        if !is_in_a_repository || !has_another_repository || own.is_empty() {
            return Ok(Vec::new());
        }

        let own: Vec<&str> = own.iter().map(|defined| defined.name.as_str()).collect();
        let used: Vec<UsedName> = input
            .repositories
            .iter()
            .enumerate()
            .flat_map(|(position, repository)| names_of_profile(ports, position, repository, &own))
            .collect();

        let findings: BTreeMap<(i64, i64), Finding> = used
            .iter()
            .filter(|name| name.is_in(&input))
            .filter_map(|name| Some((name, name.winner_in_another_repository(&used)?)))
            .map(|(name, winner)| {
                let place = (name.defined.line, name.defined.column);

                (place, name.finding(&input.path, winner))
            })
            .collect();

        Ok(findings.into_values().collect())
    }

    fn lint(
        &self,
        ports: &ValidationPorts,
        input: Document,
    ) -> Result<Vec<Finding>, ControllerError> {
        let own = read(&input.text);

        if own.syntax_mistake.is_some() {
            let already_reported_by_the_language_server = Vec::new();

            return Ok(already_reported_by_the_language_server);
        }

        let mut mistakes = mistakes_in(&own.resources);
        mistakes.extend(mistakes_of_bash(ports, &input, &own.resources, &mistakes)?);
        mistakes.extend(mistakes_in_files(ports, &input, &own.resources)?);
        mistakes.sort_by_key(|mistake| (mistake.line, mistake.column));

        Ok(errors_in(&input.path, mistakes))
    }

    fn is_copy(&self, _: &ValidationPorts, input: Document) -> Result<bool, ControllerError> {
        Ok(source_in(&input.text).is_some())
    }

    fn warn_in_copy(
        &self,
        _: &ValidationPorts,
        input: Document,
    ) -> Result<Vec<Finding>, ControllerError> {
        let Some(source) = source_in(&input.text) else {
            return Ok(Vec::new());
        };

        Ok(vec![Finding {
            path: input.path,
            line: source.line,
            column: 1,
            end_column: source.end_column,
            rule: "copy".to_string(),
            message: format!(
                "this file is a copy of {}, use {} to change it",
                source.path,
                source.edit_command(&input.default_namespace)
            ),
            severity: Severity::Warning,
        }])
    }

    fn lint_config(
        &self,
        _: &ValidationPorts,
        input: Document,
    ) -> Result<Vec<Finding>, ControllerError> {
        Ok(errors_in(&input.path, mistakes_in_config(&input.text)))
    }
}

fn errors_in(path: &str, mistakes: Vec<Mistake>) -> Vec<Finding> {
    let findings = mistakes.into_iter().map(|mistake| Finding {
        path: path.to_string(),
        line: mistake.line,
        column: mistake.column,
        end_column: mistake.end_column,
        rule: mistake.rule.to_string(),
        message: mistake.message,
        severity: Severity::Error,
    });

    findings.collect()
}

impl UsedName<'_> {
    fn is_in(&self, document: &Document) -> bool {
        document.path.ends_with(&format!("/{}", self.path)) && document.text == *self.text
    }

    fn is_the_entry_of(&self, other: &UsedName) -> bool {
        self.path == other.path && self.defined == other.defined
    }

    fn winner_in_another_repository<'a>(&self, used: &'a [UsedName]) -> Option<&'a UsedName<'a>> {
        let winner = used.iter().rev().find(|other| {
            other.defined.kind == self.defined.kind && other.defined.name == self.defined.name
        })?;
        let is_used_by_the_winner = used
            .iter()
            .any(|other| other.position == winner.position && other.is_the_entry_of(self));

        (!is_used_by_the_winner).then_some(winner)
    }

    fn finding(&self, path: &str, winner: &UsedName) -> Finding {
        Finding {
            path: path.to_string(),
            line: self.defined.line,
            column: self.defined.column,
            end_column: self.defined.end_column,
            rule: "overridden-name".to_string(),
            message: format!(
                "{} \"{}\" is defined again in {}:{} by the profile {} of namespace {}, the last definition wins",
                self.defined.kind,
                self.defined.name,
                winner.path,
                winner.defined.line,
                winner.repository.profile,
                winner.repository.namespace
            ),
            severity: Severity::Info,
        }
    }
}

fn mistakes_of_bash(
    ports: &ValidationPorts,
    document: &Document,
    resources: &[ResourceInText],
    known: &[Mistake],
) -> Result<Vec<Mistake>, ControllerError> {
    let codes: Vec<&Word> = shell_code_in(resources)
        .filter(|code| !known.iter().any(|mistake| mistake.is_at(code)))
        .collect();
    let broken = broken_codes(ports, WITHOUT_EXTGLOB, codes)?;

    if broken.is_empty() {
        return Ok(Vec::new());
    }

    let codes = broken.iter().map(|(code, _)| *code).collect();
    let broken_with_extglob = broken_codes(ports, WITH_EXTGLOB, codes)?;
    let after_extglob =
        shell_code_after_extglob(resources, &resources_of_repository(ports, document)?);

    Ok(broken
        .iter()
        .filter_map(|(code, reason)| {
            let with_extglob = broken_with_extglob.iter().find(|(other, _)| other == code);

            match with_extglob {
                Some((_, reason)) if after_extglob.contains(code) => {
                    Some(invalid_shell_code(code, reason))
                }
                None if after_extglob.contains(code) => None,
                Some(_) => Some(invalid_shell_code(code, reason)),
                None => {
                    let reason = format!("{reason}{ADVICE_FOR_EXTGLOB}");

                    Some(invalid_shell_code(code, &reason))
                }
            }
        })
        .collect())
}

fn broken_codes<'a>(
    ports: &ValidationPorts,
    options: &str,
    codes: Vec<&'a Word>,
) -> Result<Vec<(&'a Word, String)>, ControllerError> {
    if codes.is_empty() {
        return Ok(Vec::new());
    }

    let texts: Vec<&str> = iter::once(options)
        .chain(codes.iter().map(|code| code.value.as_str()))
        .collect();
    let output = output_of_shell(ports, FIRST_MISTAKE_OF_EACH_CODE, &texts)?;

    Ok(codes
        .into_iter()
        .zip(mistakes_printed_by(&output.stdout))
        .filter_map(|(code, reason)| Some((code, reason?)))
        .collect())
}

fn resources_of_repository(
    ports: &ValidationPorts,
    document: &Document,
) -> Result<Vec<ResourceInText>, ControllerError> {
    let Some((repository, file)) = document.path.rsplit_once("/resources/") else {
        return Ok(read(&document.text).resources);
    };
    let mut texts = texts_of(ports, repository)?;
    texts.insert(format!("resources/{file}"), document.text.clone());

    Ok(texts
        .values()
        .flat_map(|text| read(text).resources)
        .collect())
}

fn mistakes_in_files(
    ports: &ValidationPorts,
    document: &Document,
    resources: &[ResourceInText],
) -> Result<Vec<Mistake>, ControllerError> {
    let Some((repository, file)) = document.path.rsplit_once("/resources/") else {
        return Ok(Vec::new());
    };
    let own_path = format!("resources/{file}");
    let mut texts = texts_of(ports, repository)?;
    texts.insert(own_path.clone(), document.text.clone());

    let written: Vec<WrittenResource> = texts
        .iter()
        .filter(|(path, text)| **path == own_path || may_define_a_name_of(resources, text))
        .flat_map(|(path, text)| resources_written_in(path, &read(text).resources))
        .collect();
    let mut mistakes = repeated_names(resources, &own_path, &written);

    if !unknown_names(resources, &written).is_empty() {
        mistakes.extend(unknown_names_with_suggestions(resources, &texts));
    }

    if resources.iter().any(|resource| resource.kind == "CronJob") {
        let files: Vec<ResourceText> = texts.values().map(|text| read(text)).collect();
        let a_broken_file_may_define_the_script =
            files.iter().any(|file| file.syntax_mistake.is_some());
        let all: Vec<&ResourceInText> = files.iter().flat_map(|file| &file.resources).collect();

        if !a_broken_file_may_define_the_script {
            mistakes.extend(unknown_scripts(resources, &all));
        }
    }

    for set in sets_with_files_in(resources) {
        let directory = format!("{repository}/{}", set.directory);
        let printed = printed_by_shell(ports, LIST_FILES, &directory)?;
        let mut files: Vec<&str> = printed
            .lines()
            .map(|line| line.trim_start_matches("./"))
            .collect();
        files.sort_unstable();
        mistakes.extend(set.mistakes(&files));
    }

    Ok(mistakes)
}

fn may_contain(text: &str, names: &[&str]) -> bool {
    let may_write_a_name_with_escapes = text.contains('\\');

    may_write_a_name_with_escapes || names.iter().any(|name| text.contains(name))
}

fn unknown_names_with_suggestions(
    resources: &[ResourceInText],
    texts: &BTreeMap<String, String>,
) -> Vec<Mistake> {
    let files: Vec<(&String, ResourceText)> = texts
        .iter()
        .map(|(path, text)| (path, read(text)))
        .collect();
    let a_broken_file_may_define_the_name =
        files.iter().any(|(_, file)| file.syntax_mistake.is_some());

    if a_broken_file_may_define_the_name {
        return Vec::new();
    }

    let written: Vec<WrittenResource> = files
        .iter()
        .flat_map(|(path, file)| resources_written_in(path, &file.resources))
        .collect();

    unknown_names(resources, &written)
}

fn texts_of(
    ports: &ValidationPorts,
    repository: &str,
) -> Result<BTreeMap<String, String>, ControllerError> {
    let printed = printed_by_shell(ports, READ_FILES, &format!("{repository}/resources"))?;
    let mut texts: BTreeMap<String, String> = BTreeMap::new();
    let mut rest = printed.as_str();

    while let Some((path, after)) = rest.split_once('\0') {
        let (line, following) = after.split_once('\n').unwrap_or((after, ""));
        let path = format!("resources/{}", path.trim_start_matches("./"));
        let text = texts.entry(path).or_default();

        text.push_str(line);
        text.push('\n');
        rest = following;
    }

    Ok(texts)
}

fn output_of_shell(
    ports: &ValidationPorts,
    script: &str,
    arguments: &[&str],
) -> Result<ProgramOutput, ControllerError> {
    let program = ["-c", script, "sh"].into_iter();

    Ok(ports
        .reads
        .read_output_of_shell_program(ReadProgramOutput {
            arguments: program
                .chain(arguments.iter().copied())
                .map(String::from)
                .collect(),
            environment: Vec::new(),
        })?)
}

fn printed_by_shell(
    ports: &ValidationPorts,
    script: &str,
    directory: &str,
) -> Result<String, ControllerError> {
    let output = output_of_shell(ports, script, &[directory])?;

    if output.exit_code != 0 {
        let reason = String::from_utf8_lossy(&output.stderr);

        return Err(ControllerError::unreadable_directory(
            directory,
            reason.trim_end(),
        ));
    }

    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn names_of_profile<'a>(
    ports: &ValidationPorts,
    position: usize,
    repository: &'a Repository,
    wanted: &[&str],
) -> Vec<UsedName<'a>> {
    let reported_in_the_file_with_the_mistake = Vec::new();
    let documents = ports
        .reads
        .read_typed_documents_in_data_dir(ReadTypedDocuments {
            path: format!("{}/resources", repository.namespace),
        })
        .unwrap_or(reported_in_the_file_with_the_mistake);

    let texts: BTreeMap<&str, &Arc<str>> = documents
        .iter()
        .map(|document| (document.path.as_str(), &document.text))
        .collect();
    let names: Vec<UsedName> = texts
        .into_iter()
        .filter(|(_, text)| may_contain(text, wanted))
        .flat_map(|(path, text)| {
            let defined = defined_names_in(&read(text).resources);

            defined.into_iter().map(move |defined| UsedName {
                position,
                repository,
                path: path.to_string(),
                text: Arc::clone(text),
                defined,
            })
        })
        .collect();

    sets_of_profile(&documents, &repository.profile)
        .into_iter()
        .flat_map(|set| names.iter().filter(move |name| name.defined.set == set))
        .cloned()
        .collect()
}

fn sets_of_profile<'a>(documents: &'a [TypedDocument<Resource>], name: &str) -> Vec<&'a str> {
    documents
        .iter()
        .filter_map(|document| match &document.document {
            Resource::Profile(profile) if profile.metadata.name == name => Some(&profile.spec.refs),
            _ => None,
        })
        .flatten()
        .map(|reference| reference.name.as_str())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controller::{
        ValidationController, ValidationControllerPorts, ValidationControllerWithPorts,
    };
    use crate::port::failure::Cause;
    use crate::port::validation_reads::MockValidationReads;
    use crate::types::metadata::Metadata;
    use crate::types::profile::Profile;
    use crate::types::profile_spec::ProfileSpec;
    use crate::types::reference::Reference;

    fn controller(reads: MockValidationReads) -> ValidationControllerWithPorts {
        ValidationControllerWithPorts::new(ValidationControllerPorts {
            reads: Arc::new(reads),
        })
    }

    fn repository(namespace: &str, profile: &str) -> Repository {
        Repository {
            address: None,
            namespace: namespace.to_string(),
            profile: profile.to_string(),
        }
    }

    fn set(name: &str, resolver: &str, entry: &str) -> String {
        format!("metadata:\n  name: {name}\nspec:\n  resolverRef:\n    name: {resolver}\n    namespace: vib-system\n  keyValues:\n    - {entry}\n")
    }

    fn profile(name: &str, sets: &[&str]) -> Resource {
        let reference = |name: &&str| Reference {
            name: name.to_string(),
            namespace: None,
        };

        Resource::Profile(Profile {
            api_version: String::new(),
            kind: String::new(),
            metadata: Metadata {
                annotations: None,
                labels: None,
                name: name.to_string(),
                namespace: None,
            },
            spec: ProfileSpec {
                push: false,
                refs: sets.iter().map(reference).collect(),
                shell_file: None,
            },
        })
    }

    fn file(path: &str, text: &str, document: Resource) -> TypedDocument<Resource> {
        TypedDocument {
            path: path.to_string(),
            text: text.into(),
            document,
        }
    }

    fn messages(
        files: Vec<(&'static str, Vec<TypedDocument<Resource>>)>,
        repositories: Vec<Repository>,
        path: &str,
        text: &str,
    ) -> Result<Vec<String>, String> {
        let mut reads = MockValidationReads::new();

        reads
            .expect_read_typed_documents_in_data_dir()
            .returning(move |request| {
                files
                    .iter()
                    .find(|(namespace, _)| request.path == format!("{namespace}/resources"))
                    .map(|(_, documents)| documents.clone())
                    .ok_or_else(|| Cause::new("the directory does not exist".to_string()))
            });

        controller(reads)
            .find_overridden_names(Document {
                default_namespace: String::new(),
                path: path.to_string(),
                text: text.to_string(),
                repositories,
            })
            .map(|findings| {
                findings
                    .iter()
                    .map(|found| format!("{}:{}: {}", found.line, found.column, found.message))
                    .collect()
            })
            .map_err(|error| error.to_string())
    }

    const TEAM: &str = "/home/ada/.local/share/vib/team-a/resources/git.yaml";
    const PRIVATE: &str = "/home/ada/.local/share/vib/private/resources/kubectl.yaml";

    fn team_before_private() -> Vec<Repository> {
        vec![
            repository("team-a", "linux"),
            repository("private", "laptop"),
        ]
    }

    fn two_files(team: &str, private: &str) -> Vec<(&'static str, Vec<TypedDocument<Resource>>)> {
        vec![
            (
                "team-a",
                vec![file(
                    "team-a/resources/git.yaml",
                    team,
                    profile("linux", &["tools"]),
                )],
            ),
            (
                "private",
                vec![file(
                    "private/resources/kubectl.yaml",
                    private,
                    profile("laptop", &["tools"]),
                )],
            ),
        ]
    }

    #[test]
    fn a_name_that_a_later_repository_defines_again_gets_an_info_with_the_place_of_the_winner() {
        let team = set("tools", "alias", "k: kubectl");
        let private = format!("---\n{}", set("tools", "alias", "k: kubecolor"));
        let want = "8:7: alias \"k\" is defined again in private/resources/kubectl.yaml:9 by the profile laptop of namespace private, the last definition wins";

        assert_eq!(
            messages(
                two_files(&team, &private),
                team_before_private(),
                TEAM,
                &team
            ),
            Ok(vec![want.to_string()])
        );
        assert_eq!(
            messages(
                two_files(&team, &private),
                team_before_private(),
                PRIVATE,
                &private
            ),
            Ok(Vec::new())
        );
    }

    #[test]
    fn the_info_never_says_that_a_variable_is_unused_when_the_later_value_contains_it() {
        let team = set("tools", "environment", "PATH: $HOME/team/bin:$PATH");
        let private = set("tools", "environment", "PATH: $HOME/go/bin:$PATH");
        let want = "8:7: variable \"PATH\" is defined again in private/resources/kubectl.yaml:8 by the profile laptop of namespace private, the last definition wins";

        assert_eq!(
            messages(
                two_files(&team, &private),
                team_before_private(),
                TEAM,
                &team
            ),
            Ok(vec![want.to_string()])
        );
    }

    #[test]
    fn an_alias_and_a_variable_with_one_name_are_both_used() {
        let team = set("tools", "alias", "k: kubectl");
        let private = set("tools", "environment", "k: kubectl");

        assert_eq!(
            messages(
                two_files(&team, &private),
                team_before_private(),
                TEAM,
                &team
            ),
            Ok(Vec::new())
        );
    }

    #[test]
    fn a_name_outside_of_the_profiles_in_the_config_gets_no_message() {
        let team = set("tools", "alias", "k: kubectl");
        let private = set("other", "alias", "k: kubecolor");

        assert_eq!(
            messages(
                two_files(&team, &private),
                team_before_private(),
                TEAM,
                &team
            ),
            Ok(Vec::new())
        );
        assert_eq!(
            messages(
                two_files(&team, &private),
                team_before_private(),
                "/home/ada/notes/git.yaml",
                &team
            ),
            Ok(Vec::new())
        );
    }

    #[test]
    fn another_text_below_the_same_directory_name_gets_no_message() {
        let team = set("tools", "alias", "k: kubectl");

        assert_eq!(
            messages(
                two_files(&team, &team),
                team_before_private(),
                "/home/ada/old/team-a/resources/git.yaml",
                &set("tools", "alias", "k: other")
            ),
            Ok(Vec::new())
        );
    }

    #[test]
    fn a_name_that_two_profiles_of_one_repository_use_is_not_overridden() {
        let team = set("tools", "alias", "k: kubectl");
        let documents = vec![
            file(
                "team-a/resources/git.yaml",
                &team,
                profile("linux", &["tools"]),
            ),
            file(
                "team-a/resources/git.yaml",
                &team,
                profile("mac", &["tools"]),
            ),
        ];

        assert_eq!(
            messages(
                vec![("team-a", documents)],
                vec![repository("team-a", "linux"), repository("team-a", "mac")],
                TEAM,
                &team
            ),
            Ok(Vec::new())
        );
    }

    #[test]
    fn a_repository_that_vib_cannot_read_does_not_stop_the_lint_of_the_others() {
        let team = set("tools", "alias", "k: kubectl");
        let private = set("tools", "alias", "k: kubecolor");
        let mut repositories = team_before_private();
        repositories.push(repository("missing", "linux"));

        let found = messages(two_files(&team, &private), repositories, TEAM, &team);

        assert!(
            found.as_ref().is_ok_and(|messages| messages.len() == 1),
            "{found:?}"
        );
    }

    fn lint(path: &str, text: &str) -> Result<Vec<Finding>, String> {
        controller(MockValidationReads::new())
            .lint(Document {
                default_namespace: String::new(),
                path: path.to_string(),
                text: text.to_string(),
                repositories: Vec::new(),
            })
            .map_err(|error| error.to_string())
    }

    #[test]
    fn a_mistake_becomes_a_finding_of_the_file_that_the_editor_shows() {
        let finding = Finding {
            path: "/home/ada/laptop.yaml".to_string(),
            line: 5,
            column: 13,
            end_column: 16,
            rule: "repeated-set".to_string(),
            message: "set \"git\" is listed twice".to_string(),
            severity: Severity::Error,
        };

        assert_eq!(
            lint(
                "/home/ada/laptop.yaml",
                "kind: Profile\nspec:\n  refs:\n    - name: git\n    - name: git\n"
            ),
            Ok(vec![finding])
        );
    }

    #[test]
    fn a_text_that_the_schema_refuses_gives_no_second_message() {
        for text in [
            "kind: [",
            "kind: Profile\n",
            "kind: Profile\nspec:\n  refs: git\n",
        ] {
            assert_eq!(lint("laptop.yaml", text), Ok(Vec::new()), "{text}");
        }
    }
}
