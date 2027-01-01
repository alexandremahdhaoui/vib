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
use std::error::Error;
use std::iter::successors;
use std::sync::Arc;

use regex::Regex;

use crate::controller::{ControllerError, ResourceControllerImpl, ResourceMethods, ResourcePorts};
use crate::port::failure::Cause;
use crate::types::clone_spec::CloneSpec;
use crate::types::cloned_repository::ClonedRepository;
use crate::types::cron_job_spec::CronJobSpec;
use crate::types::edited_resource::EditedResource;
use crate::types::expression_set::ExpressionSet;
use crate::types::failures::Failures;
use crate::types::forge_workspace::ForgeWorkspace;
use crate::types::found_line::FoundLine;
use crate::types::profile::Profile;
use crate::types::query::Query;
use crate::types::reference::Reference;
use crate::types::repository::Repository;
use crate::types::resolver::Resolver;
use crate::types::resolver_spec::ResolverSpec;
use crate::types::resource::Resource;
use crate::types::run::{
    EditFile, NamedFile, ProgramOutput, ReadFiles, ReadProgramOutput, ReadTypedDocuments,
    TypedDocument,
};
use crate::types::search::Search;
use crate::types::selection::Selection;
use crate::types::text::Text;
use crate::util::bash_mistakes::turns_on_extglob;
use crate::util::cloned_directory::{ClonedDirectory, ClonedKind};
use crate::util::config_text::is_a_namespace;
use crate::util::cron_table::CronEntry;
use crate::util::installed_file::without_dots;
use crate::util::near_word::suggestion;
use crate::util::resource_mistakes::{
    mistakes_in, unknown_scripts, BUILT_IN_RESOLVERS, SYSTEM_NAMESPACE,
};
use crate::util::resource_text::{read, ResourceText};
use crate::util::shell_text::filled_template;
use crate::util::written_resource::{
    doc_set_in_a_profile, group_of, readable, resources_written_in, same_name, WrittenResource,
    KINDS,
};

const BINARY_MATCH: &str = "binary file matches";

const EVERY_KIND: &str = "all";

const KINDS_OF_GET: &str =
    "all, cronjob, docset, expressionset, fileset, forgeworkspace, profile, repository, resolver or scriptset";

const KINDS_OF_RENDER: &str = "expressionset or profile";

const DIRECTORIES_WITH_TEXT: [&str; 3] = ["docs", "files", "scripts"];

pub(super) const DIRECTORY_OF_SCRIPTS: &str = ".local/bin/";

const PATH_BELOW_HOME: &str = r#"case $1 in
  /*) path=$1 ;;
  *) path=${PWD%/}/$1 ;;
esac
home=${HOME%/}/
case $path in
  "$home"*) printf %s "${path#"$home"}" ;;
  *) exit 3 ;;
esac"#;

const OUTSIDE_OF_HOME: i32 = 3;

pub(super) struct Store {
    namespace: String,
    texts: BTreeMap<String, Arc<str>>,
    documents: Vec<TypedDocument<Resource>>,
}

pub(super) struct DescribedResource {
    pub(super) lines: Vec<(&'static str, String)>,
    pub(super) clone: Option<ClonedDirectory>,
    pub(super) cron_entry: Option<CronEntry>,
    pub(super) directory: Option<String>,
    pub(super) profiles: Vec<String>,
}

pub(super) struct ShellCode {
    pub(super) entry: String,
    pub(super) text: String,
    pub(super) written: String,
    pub(super) turns_on_extglob: bool,
}

struct Form<'a> {
    template: &'a str,
    arguments: Vec<&'a str>,
}

impl ResourceMethods for ResourceControllerImpl {
    fn edit(&self, ports: &ResourcePorts, input: EditedResource) -> Result<Text, ControllerError> {
        if input.name.is_empty() {
            return Err(ControllerError::missing_resource_name());
        }

        let (namespace, resource) = if input.name.contains('/') {
            source_of_path(ports, &input)?
        } else {
            let namespace = chosen(
                &input.namespace,
                &input.default_namespace,
                &input.repositories,
            )?;

            (namespace, resource_to_edit(ports, namespace, &input)?)
        };
        let directory = match resource.kind.as_str() {
            "docset" => "docs",
            "fileset" => "files",
            "scriptset" => "scripts",
            _ if input.file.is_empty() => "",
            kind => {
                return Err(ControllerError::file_of_another_kind(
                    readable(kind),
                    input.name,
                ));
            }
        };
        let path = if input.file.is_empty() {
            resource.path
        } else {
            format!("{namespace}/{directory}/{}/{}", input.name, input.file)
        };

        ports
            .reads
            .edit_file_in_data_dir(EditFile { path: path.clone() })?;
        store_of(ports, namespace)?;

        let next = match resource.kind.as_str() {
            "docset" => "",
            _ => ", run vib sync to install your changes",
        };

        Ok(Text {
            text: format!("Edited {path}{next}"),
        })
    }

    fn get(
        &self,
        ports: &ResourcePorts,
        input: Query,
        failures: &mut Failures,
    ) -> Result<Vec<Resource>, ControllerError> {
        let kind = input.kind.to_lowercase();

        if kind.is_empty() {
            return Err(ControllerError::missing_kind());
        }

        let kinds: &[&str] = match KINDS.iter().position(|known| *known == kind) {
            Some(position) => &KINDS[position..=position],
            None if kind == EVERY_KIND && input.names.is_empty() => &KINDS,
            None if kind == EVERY_KIND => return Err(ControllerError::name_of_every_kind()),
            None => {
                return Err(ControllerError::unknown_kind(input.kind, KINDS_OF_GET));
            }
        };

        let selected = |store: &Store| -> Result<Vec<Resource>, ControllerError> {
            let mut found = Vec::new();

            for kind in kinds {
                found.extend(store.selected(kind, &input.names)?);
            }

            Ok(found)
        };

        if input.all_namespaces {
            return self.get_in_every_namespace(ports, &input, failures, selected);
        }

        let namespace = chosen(
            &input.namespace,
            &input.default_namespace,
            &input.repositories,
        )?;
        let repository = SearchedRepository {
            ports,
            namespace,
            command: "vib get",
            is_forced: input.force,
        };

        repository.answer(failures, selected)
    }

    fn grep(
        &self,
        ports: &ResourcePorts,
        input: Search,
        failures: &mut Failures,
    ) -> Result<Vec<FoundLine>, ControllerError> {
        let pattern = Regex::new(&input.pattern).map_err(|error| {
            let text = error.to_string();
            let reason = text.lines().last().unwrap_or_default();

            ControllerError::invalid_pattern(&input.pattern, reason.trim_start_matches("error: "))
        })?;

        let namespace = chosen(
            &input.namespace,
            &input.default_namespace,
            &input.repositories,
        )?;
        let repository = SearchedRepository {
            ports,
            namespace,
            command: "vib grep",
            is_forced: input.force,
        };
        let mut texts = repository.answer(failures, |store| Ok(store.texts.clone()))?;

        for directory in DIRECTORIES_WITH_TEXT {
            texts.extend(texts_below(ports, &format!("{namespace}/{directory}"))?);
        }

        let lines = texts.iter().flat_map(|(path, text)| {
            let is_binary = text.contains('\0');
            let shown = if is_binary { 1 } else { usize::MAX };
            let found = (1..)
                .zip(text.lines())
                .filter(|(_, text)| pattern.is_match(text));

            found.take(shown).map(move |(line, text)| FoundLine {
                path: path.clone(),
                line,
                text: if is_binary { BINARY_MATCH } else { text }.to_string(),
            })
        });

        Ok(lines.collect())
    }

    fn render(
        &self,
        ports: &ResourcePorts,
        input: Selection,
        failures: &mut Failures,
    ) -> Result<Text, ControllerError> {
        let kind = input.kind.to_lowercase();

        match kind.as_str() {
            "" if input.name.is_empty() => return self.text_of_the_config(ports, &input, failures),
            "expressionset" | "profile" if input.name.is_empty() => {
                return Err(ControllerError::missing_name(kind));
            }
            "expressionset" | "profile" => {}
            "cronjob" | "docset" | "fileset" | "forgeworkspace" | "repository" | "resolver"
            | "scriptset" => {
                return Err(ControllerError::no_shell_code(readable(&kind)));
            }
            _ => {
                return Err(ControllerError::unknown_kind(input.kind, KINDS_OF_RENDER));
            }
        }

        let namespace = chosen(
            &input.namespace,
            &input.default_namespace,
            &input.repositories,
        )?;
        let repository = SearchedRepository {
            ports,
            namespace,
            command: "vib render",
            is_forced: input.force,
        };
        let text = repository.answer(failures, |store| {
            if kind == "profile" {
                store.text_of_profile(&input.name)
            } else {
                store.text_of_the_set_named(&input.name)
            }
        })?;

        Ok(Text { text })
    }
}

impl ResourceControllerImpl {
    fn get_in_every_namespace(
        &self,
        ports: &ResourcePorts,
        input: &Query,
        failures: &mut Failures,
        selected: impl Fn(&Store) -> Result<Vec<Resource>, ControllerError>,
    ) -> Result<Vec<Resource>, ControllerError> {
        if !input.names.is_empty() {
            return Err(ControllerError::name_in_every_namespace());
        }

        if input.repositories.is_empty() {
            return Err(ControllerError::no_repositories());
        }

        refuse_an_invalid_namespace(&input.repositories)?;

        let mut found = Vec::new();
        let mut broken = Vec::new();

        for Repository { namespace, .. } in &input.repositories {
            let repository = SearchedRepository {
                ports,
                namespace,
                command: "vib get",
                is_forced: input.force,
            };
            let resources = if input.force {
                repository.answer(failures, &selected)
            } else {
                store_of(ports, namespace).and_then(|store| selected(&store))
            };

            match resources {
                Ok(resources) => found.push((namespace, resources)),
                Err(error) => broken.push((namespace, error)),
            }
        }

        let is_useful = !found.is_empty();
        refuse_or_leave_out(broken, is_useful, input.force, "vib get", failures)?;

        Ok(found
            .into_iter()
            .flat_map(|(namespace, resources)| {
                resources
                    .into_iter()
                    .map(|resource| in_namespace(resource, namespace))
            })
            .collect())
    }

    fn text_of_the_config(
        &self,
        ports: &ResourcePorts,
        input: &Selection,
        failures: &mut Failures,
    ) -> Result<Text, ControllerError> {
        refuse_an_invalid_namespace(&input.repositories)?;

        if input.repositories.is_empty() || !input.namespace.is_empty() {
            chosen(&input.namespace, "", &input.repositories)?;
        }

        let selected = input
            .repositories
            .iter()
            .filter(|entry| input.namespace.is_empty() || entry.namespace == input.namespace);
        let mut texts = Vec::new();
        let mut broken = Vec::new();

        for entry in selected {
            let store = store_of(ports, &entry.namespace);

            match store.and_then(|store| store.text_of_profile(&entry.profile)) {
                Ok(text) => texts.push(text),
                Err(error) => broken.push((&entry.namespace, error)),
            }
        }

        let is_useful = !texts.is_empty();
        refuse_or_leave_out(broken, is_useful, input.force, "vib render", failures)?;

        Ok(Text {
            text: texts.join("\n"),
        })
    }
}

fn refuse_or_leave_out(
    mut broken: Vec<(&String, ControllerError)>,
    is_useful: bool,
    is_forced: bool,
    command: &str,
    failures: &mut Failures,
) -> Result<(), ControllerError> {
    if !is_useful && !broken.is_empty() {
        return Err(broken.remove(0).1);
    }

    for (namespace, error) in &broken {
        let mistake = mistakes_in_one_line(error);

        if !is_forced {
            return Err(ControllerError::broken_repository(
                namespace,
                sentence(mistake),
                command,
            ));
        }

        failures.fail_after(format!("left out {namespace}, {mistake}"));
    }

    Ok(())
}

fn in_namespace(mut resource: Resource, namespace: &str) -> Resource {
    let metadata = match &mut resource {
        Resource::CronJob(job) => &mut job.metadata,
        Resource::Repository(repository) => &mut repository.metadata,
        Resource::ForgeWorkspace(workspace) => &mut workspace.metadata,
        Resource::DocSet(set) => &mut set.metadata,
        Resource::ExpressionSet(set) => &mut set.metadata,
        Resource::FileSet(set) => &mut set.metadata,
        Resource::Profile(profile) => &mut profile.metadata,
        Resource::Resolver(resolver) => &mut resolver.metadata,
        Resource::ScriptSet(set) => &mut set.metadata,
    };
    metadata.namespace = Some(namespace.to_string());

    resource
}

fn store_of(ports: &ResourcePorts, namespace: &str) -> Result<Store, ControllerError> {
    let documents = ports
        .reads
        .read_typed_documents_in_data_dir(ReadTypedDocuments {
            path: format!("{namespace}/resources"),
        })
        .map_err(|cause| {
            cause.during(format!(
                "reading the repository of namespace \"{namespace}\""
            ))
        })?;

    Store::of(namespace, documents)
}

struct SearchedRepository<'a> {
    ports: &'a ResourcePorts<'a>,
    namespace: &'a str,
    command: &'a str,
    is_forced: bool,
}

impl SearchedRepository<'_> {
    fn answer<Answer>(
        &self,
        failures: &mut Failures,
        answer_from: impl Fn(&Store) -> Result<Answer, ControllerError>,
    ) -> Result<Answer, ControllerError> {
        let error = match store_of(self.ports, self.namespace) {
            Ok(store) => return answer_from(&store),
            Err(error) => error,
        };
        let (healthy, mistakes) = self.healthy_files();
        let healthy = Store::of(self.namespace, healthy);

        let Ok(answer) = healthy.and_then(|healthy| answer_from(&healthy)) else {
            return Err(error);
        };

        if mistakes.is_empty() {
            return Err(error);
        }

        if !self.is_forced {
            return Err(ControllerError::broken_file(
                sentence(mistakes.join(", ")),
                self.command,
            ));
        }

        for mistake in mistakes {
            failures.fail_after(mistake);
        }

        Ok(answer)
    }

    fn healthy_files(&self) -> (Vec<TypedDocument<Resource>>, Vec<String>) {
        let (ports, namespace) = (self.ports, self.namespace);
        let path = format!("{namespace}/resources");
        let files = ports
            .reads
            .read_files_in_data_dir(ReadFiles { path: path.clone() });
        let mut healthy = Vec::new();
        let mut mistakes = Vec::new();

        for file in files.ok().flatten().unwrap_or_default() {
            if !is_a_resource_file(&file.path) {
                continue;
            }

            let file = NamedFile {
                path: format!("{path}/{}", file.path),
                ..file
            };
            let documents = ports.reads.read_typed_documents_of(vec![file]);

            match documents
                .map_err(ControllerError::from)
                .and_then(|documents| Store::of(namespace, documents.clone()).map(|_| documents))
            {
                Ok(documents) => healthy.extend(documents),
                Err(error) => mistakes.push(mistakes_in_one_line(&error)),
            }
        }

        (healthy, mistakes)
    }
}

impl Store {
    pub(super) fn of(
        namespace: &str,
        documents: Vec<TypedDocument<Resource>>,
    ) -> Result<Self, ControllerError> {
        let mut texts = BTreeMap::new();

        for document in &documents {
            if texts.contains_key(&document.path) {
                continue;
            }

            let path = &document.path;
            let mistakes = mistakes_in(&read(&document.text).resources);

            if let Some(mistake) = mistakes.into_iter().next() {
                return Err(ControllerError::invalid_file(format!(
                    "{path}:{}:{}: {}",
                    mistake.line, mistake.column, mistake.message
                )));
            }

            texts.insert(path.clone(), document.text.clone());
        }

        let store = Store {
            namespace: namespace.to_string(),
            texts,
            documents,
        };
        store.refuse_two_resources_with_one_name()?;

        Ok(store)
    }

    fn refuse_two_resources_with_one_name(&self) -> Result<(), ControllerError> {
        let mut seen = BTreeMap::new();

        for document in &self.documents {
            let (kind, name) = identity(&document.document);
            let place = (kind, &document.path);

            if let Some((other, earlier)) = seen.insert((group_of(kind), name), place) {
                return Err(ControllerError::invalid_file(format!(
                    "{}: {}",
                    document.path,
                    same_name(kind, name, other, earlier)
                )));
            }
        }

        Ok(())
    }

    fn selected(&self, kind: &str, names: &[String]) -> Result<Vec<Resource>, ControllerError> {
        let by_name: BTreeMap<&str, &Resource> = self
            .documents
            .iter()
            .map(|document| (identity(&document.document), &document.document))
            .filter(|((other, _), _)| *other == kind)
            .map(|((_, name), resource)| (name, resource))
            .collect();

        if let Some(missing) = names
            .iter()
            .find(|name| !by_name.contains_key(name.as_str()))
        {
            return Err(self.not_found(kind, missing, None));
        }

        let is_asked = |name: &str| names.is_empty() || names.iter().any(|other| other == name);

        Ok(by_name
            .into_iter()
            .filter(|(name, _)| is_asked(name))
            .map(|(_, resource)| resource.clone())
            .collect())
    }

    fn text_of_profile(&self, name: &str) -> Result<String, ControllerError> {
        Ok(text_of(&self.shell_code_of_profile(name)?))
    }

    pub(super) fn shell_code_of_profile(
        &self,
        name: &str,
    ) -> Result<Vec<ShellCode>, ControllerError> {
        let mut codes = Vec::new();

        for document in self.sets_of_profile(name)? {
            if let Resource::ExpressionSet(set) = &document.document {
                codes.extend(self.shell_code_of_set(&document.path, set)?);
            }
        }

        Ok(codes)
    }

    pub(super) fn texts(&self) -> &BTreeMap<String, Arc<str>> {
        &self.texts
    }

    pub(super) fn profile(&self, name: &str) -> Result<(&str, &Profile), ControllerError> {
        self.documents
            .iter()
            .find_map(|document| match &document.document {
                Resource::Profile(profile) if profile.metadata.name == name => {
                    Some((document.path.as_str(), profile))
                }
                _ => None,
            })
            .ok_or_else(|| self.not_found("profile", name, None))
    }

    pub(super) fn profiles(&self) -> Vec<&Profile> {
        let profiles = self
            .documents
            .iter()
            .filter_map(|document| match &document.document {
                Resource::Profile(profile) => Some((&profile.metadata.name, profile)),
                _ => None,
            });
        let by_name: BTreeMap<&String, &Profile> = profiles.collect();

        by_name.into_values().collect()
    }

    pub(super) fn resources_called(&self, kind: &str, name: &str) -> Vec<DescribedResource> {
        let documents = self.documents.iter();
        let is_wanted = |(known_kind, known_name): (&str, &str)| {
            known_name == name && (kind.is_empty() || known_kind == kind)
        };

        documents
            .filter(|document| is_wanted(identity(&document.document)))
            .map(|document| {
                let (kind, description, directory) = facts_about(&document.document);
                let cron_entry = self.cron_entry_of(&document.document);
                let clone = cloned_directory_of(document);
                let profiles = self.profiles_with(name);
                let mut lines = vec![
                    ("Kind", kind.to_string()),
                    ("Name", name.to_string()),
                    ("Description", description),
                    ("Source", document.path.clone()),
                ];

                if group_of(identity(&document.document).0) == "set" {
                    let names = if profiles.is_empty() {
                        "none".to_string()
                    } else {
                        profiles.join(", ")
                    };
                    lines.push(("Profile", names));
                }

                DescribedResource {
                    lines,
                    clone,
                    cron_entry,
                    directory,
                    profiles,
                }
            })
            .collect()
    }

    pub(super) fn cron_entry_of(&self, resource: &Resource) -> Option<CronEntry> {
        let Resource::CronJob(job) = resource else {
            return None;
        };
        let CronJobSpec { schedule, script } = &job.spec;

        Some(CronEntry::new(
            &self.namespace,
            &job.metadata.name,
            schedule,
            script,
        ))
    }

    pub(super) fn refuse_an_unknown_script(&self) -> Result<(), ControllerError> {
        let texts: Vec<(&String, ResourceText)> = self
            .texts
            .iter()
            .map(|(path, text)| (path, read(text)))
            .collect();
        let all: Vec<_> = texts.iter().flat_map(|(_, text)| &text.resources).collect();

        for (path, text) in &texts {
            if let Some(mistake) = unknown_scripts(&text.resources, &all).first() {
                return Err(ControllerError::invalid_file(format!(
                    "{path}:{}:{}: {}",
                    mistake.line, mistake.column, mistake.message
                )));
            }
        }

        Ok(())
    }

    pub(super) fn names_of(&self, kind: &str) -> Vec<&str> {
        self.documents
            .iter()
            .map(|document| identity(&document.document))
            .filter(|(known, _)| *known == kind)
            .map(|(_, name)| name)
            .collect()
    }

    fn profiles_with(&self, set: &str) -> Vec<String> {
        let profiles = self
            .documents
            .iter()
            .filter_map(|document| match &document.document {
                Resource::Profile(profile) => Some(profile),
                _ => None,
            });

        profiles
            .filter(|profile| profile.spec.refs.iter().any(|used| used.name == set))
            .map(|profile| profile.metadata.name.clone())
            .collect()
    }

    pub(super) fn description_of(&self, set: &str, script: &str) -> Option<&str> {
        let scripts = self
            .documents
            .iter()
            .find_map(|document| match &document.document {
                Resource::ScriptSet(found) if found.metadata.name == set => {
                    Some(&found.spec.scripts)
                }
                _ => None,
            })?;

        scripts
            .iter()
            .find(|found| found.name == script)
            .map(|found| found.description.as_str())
    }

    pub(super) fn sets_of_profile(
        &self,
        name: &str,
    ) -> Result<Vec<&TypedDocument<Resource>>, ControllerError> {
        let (path, profile) = self.profile(name)?;
        let references = profile.spec.refs.iter();

        references
            .map(|reference| {
                let set = self
                    .documents
                    .iter()
                    .filter(|_| reference.namespace.is_none())
                    .find(|document| {
                        let (kind, name) = identity(&document.document);

                        name == reference.name && group_of(kind) == "set"
                    })
                    .ok_or_else(|| self.not_found("set", &reference.name, Some(path)))?;

                if let Resource::DocSet(_) = set.document {
                    let reason = doc_set_in_a_profile(&reference.name);

                    return Err(ControllerError::invalid_file(format!("{path}: {reason}")));
                }

                Ok(set)
            })
            .collect()
    }

    fn text_of_the_set_named(&self, name: &str) -> Result<String, ControllerError> {
        let (path, set) = self
            .documents
            .iter()
            .find_map(|document| match &document.document {
                Resource::ExpressionSet(set) if set.metadata.name == name => {
                    Some((&document.path, set))
                }
                _ => None,
            })
            .ok_or_else(|| self.not_found("expressionset", name, None))?;

        Ok(text_of(&self.shell_code_of_set(path, set)?))
    }

    fn shell_code_of_set(
        &self,
        path: &str,
        set: &ExpressionSet,
    ) -> Result<Vec<ShellCode>, ControllerError> {
        let resolver = &set.spec.resolver_ref;
        let form = self.form_of(resolver, path)?;
        let is_built_in = resolver.namespace.as_deref() == Some(SYSTEM_NAMESPACE);
        let is_function = is_built_in && resolver.name == "function";
        let is_plain = is_built_in && resolver.name == "plain";
        let name_is_code_that_may_contain_a_secret = is_plain;

        (1..)
            .zip(entries_of(set))
            .map(|(number, (name, value))| {
                let entry = if name_is_code_that_may_contain_a_secret {
                    format!("{path}: entry {number} of \"{}\"", set.metadata.name)
                } else {
                    format!("{path}: entry \"{name}\"")
                };
                let text = form.text_of(name, value).map_err(|reason| {
                    ControllerError::invalid_file(format!("{entry}: {reason}"))
                })?;
                let written = if is_function { value } else { &text }.to_string();

                Ok(ShellCode {
                    turns_on_extglob: is_plain && turns_on_extglob(&text),
                    entry,
                    text,
                    written,
                })
            })
            .collect()
    }

    fn form_of<'a>(
        &'a self,
        reference: &'a Reference,
        path: &str,
    ) -> Result<Form<'a>, ControllerError> {
        let built_in = || {
            BUILT_IN_RESOLVERS
                .iter()
                .find(|(name, _, _)| *name == reference.name)
                .map(|(_, template, arguments)| Form {
                    template,
                    arguments: arguments.to_vec(),
                })
        };

        let own = || {
            self.documents
                .iter()
                .find_map(|document| match &document.document {
                    Resource::Resolver(resolver) if resolver.metadata.name == reference.name => {
                        Some(form_of_resolver(resolver))
                    }
                    _ => None,
                })
        };

        let form = match reference.namespace.as_deref() {
            None => own(),
            Some(SYSTEM_NAMESPACE) => built_in(),
            Some(_) => None,
        };

        form.ok_or_else(|| self.not_found("resolver", &reference.name, Some(path)))
    }

    fn not_found(&self, kind: &str, name: &str, asked_by: Option<&str>) -> ControllerError {
        let known = self
            .documents
            .iter()
            .map(|document| identity(&document.document))
            .filter(|(other, _)| *other == kind || group_of(other) == kind)
            .map(|(_, name)| name);
        let suggestion = suggestion(name, known);
        let kind = readable(kind);

        match asked_by {
            None => ControllerError::resource_not_found(kind, name, &self.namespace, suggestion),
            Some(path) => ControllerError::invalid_file(format!(
                "{path}: cannot find {kind} \"{name}\"{suggestion}"
            )),
        }
    }
}

impl Form<'_> {
    fn text_of(&self, name: &str, value: &str) -> Result<String, String> {
        let arguments: Vec<&str> = self
            .arguments
            .iter()
            .map(|argument| if *argument == "key" { name } else { value })
            .collect();

        filled_template(self.template, &arguments)
    }
}

pub(super) fn is_a_resource_file(path: &str) -> bool {
    path.ends_with(".yaml") || path.ends_with(".yml")
}

pub(super) fn with_every_cause(error: &dyn Error) -> String {
    let texts: Vec<String> = successors(Some(error), |error| (*error).source())
        .map(ToString::to_string)
        .collect();

    texts.join(": ")
}

pub(super) fn mistakes_in_one_line(error: &dyn Error) -> String {
    let text = with_every_cause(error);
    let lines: Vec<&str> = text.lines().map(str::trim).collect();

    lines.join(", ").replace(":, ", ": ")
}

pub(super) fn sentence(text: String) -> String {
    if text.ends_with('?') {
        text
    } else {
        text + "."
    }
}

fn texts_below(
    ports: &ResourcePorts,
    directory: &str,
) -> Result<Vec<(String, Arc<str>)>, ControllerError> {
    let files = ports.reads.read_files_in_data_dir(ReadFiles {
        path: directory.to_string(),
    })?;
    let texts = files.unwrap_or_default().into_iter().map(|file| {
        let text = String::from_utf8_lossy(&file.content);

        (format!("{directory}/{}", file.path), Arc::from(text))
    });

    Ok(texts.collect())
}

fn resource_to_edit(
    ports: &ResourcePorts,
    namespace: &str,
    input: &EditedResource,
) -> Result<WrittenResource, ControllerError> {
    let name = input.name.as_str();
    let directory = format!("{namespace}/resources");
    let files = ports.reads.read_files_in_data_dir(ReadFiles {
        path: directory.clone(),
    })?;
    let texts: Vec<(String, ResourceText)> = files
        .unwrap_or_default()
        .iter()
        .filter(|file| is_a_resource_file(&file.path))
        .map(|file| {
            let path = format!("{directory}/{}", file.path);

            (path, read(&String::from_utf8_lossy(&file.content)))
        })
        .collect();
    let written: Vec<WrittenResource> = texts
        .iter()
        .flat_map(|(path, text)| resources_written_in(path, &text.resources))
        .collect();
    let suggestion = suggestion(name, written.iter().map(|resource| resource.name.as_str()));
    let mut found: Vec<WrittenResource> = written
        .into_iter()
        .filter(|resource| resource.name == name)
        .collect();

    if found.len() > 1 {
        let paths: Vec<&str> = found.iter().map(|found| found.path.as_str()).collect();

        return Err(ControllerError::ambiguous_name(name, paths.join(" and ")));
    }

    if let Some(resource) = found.pop() {
        return Ok(resource);
    }

    let broken = texts
        .iter()
        .find_map(|(path, text)| Some((path, text.syntax_mistake.as_ref()?)));

    if let Some((path, mistake)) = broken {
        return Err(ControllerError::invalid_file(format!(
            "{path}:{}:{}: {}",
            mistake.place.line, mistake.place.column, mistake.message
        )));
    }

    let is_called = |_: &str, file: &str| file == name;
    let installed = match sources_in(ports, &input.repositories, namespace, is_called) {
        Ok(installed) => only_one(name, installed)?,
        Err(error) if suggestion.is_empty() => {
            let reason = mistakes_in_one_line(&error);
            let reason = format!(", and cannot search the installed files: {reason}");

            return Err(ControllerError::resource_not_found(
                "resource", name, namespace, reason,
            ));
        }
        Err(_) => None,
    };

    installed
        .map(|(_, source)| source)
        .ok_or_else(|| ControllerError::resource_not_found("resource", name, namespace, suggestion))
}

fn source_of_path<'a>(
    ports: &ResourcePorts,
    input: &'a EditedResource,
) -> Result<(&'a str, WrittenResource), ControllerError> {
    asked(&input.namespace, &input.repositories)?;

    let read = |request| ports.reads.read_output_of_shell_program(request);
    let path = path_in_home_directory(read, &input.name)?;
    let is_installed_there =
        |target: &str, file: &str| path.as_deref() == Some(&format!("{target}{file}"));
    let installed = sources_in(
        ports,
        &input.repositories,
        &input.namespace,
        is_installed_there,
    )?;

    only_one(&input.name, installed)?
        .ok_or_else(|| ControllerError::nothing_to_describe(&input.name))
}

fn only_one<'a>(
    name: &str,
    mut sources: Vec<(&'a str, WrittenResource)>,
) -> Result<Option<(&'a str, WrittenResource)>, ControllerError> {
    if sources.len() > 1 {
        let paths: Vec<&str> = sources
            .iter()
            .map(|(_, source)| source.path.as_str())
            .collect();

        return Err(ControllerError::ambiguous_name(name, paths.join(" and ")));
    }

    Ok(sources.pop())
}

fn sources_in<'a>(
    ports: &ResourcePorts,
    repositories: &'a [Repository],
    namespace: &str,
    is_wanted: impl Fn(&str, &str) -> bool,
) -> Result<Vec<(&'a str, WrittenResource)>, ControllerError> {
    let mut sources = Vec::new();

    for repository in asked(namespace, repositories)? {
        let namespace = repository.namespace.as_str();
        let store = store_of(ports, namespace)?;

        for document in store.sets_of_profile(&repository.profile)? {
            let (directory, target, scripts) = match &document.document {
                Resource::FileSet(set) => (format!("files/{}", set.metadata.name), "", None),
                Resource::ScriptSet(set) => (
                    format!("scripts/{}", set.metadata.name),
                    DIRECTORY_OF_SCRIPTS,
                    Some(&set.spec.scripts),
                ),
                Resource::CronJob(_)
                | Resource::DocSet(_)
                | Resource::ExpressionSet(_)
                | Resource::Profile(_)
                | Resource::Repository(_)
                | Resource::Resolver(_)
                | Resource::ForgeWorkspace(_) => continue,
            };
            let directory = format!("{namespace}/{directory}");
            let files = ports.reads.read_files_in_data_dir(ReadFiles {
                path: directory.clone(),
            })?;
            let is_installed = |file: &NamedFile| {
                scripts.is_none_or(|scripts| scripts.iter().any(|script| script.name == file.path))
            };
            let wanted = files
                .unwrap_or_default()
                .into_iter()
                .filter(|file| is_installed(file) && is_wanted(target, &file.path));

            sources.extend(wanted.map(|file| {
                let source = WrittenResource {
                    kind: "file".to_string(),
                    path: format!("{directory}/{}", file.path),
                    name: file.path,
                };

                (namespace, source)
            }));
        }
    }

    Ok(sources)
}

pub(super) fn path_in_home_directory(
    read_output_of_shell_program: impl FnOnce(ReadProgramOutput) -> Result<ProgramOutput, Cause>,
    path: &str,
) -> Result<Option<String>, ControllerError> {
    let output = read_output_of_shell_program(ReadProgramOutput {
        arguments: ["-c", PATH_BELOW_HOME, "sh", path]
            .map(String::from)
            .to_vec(),
        environment: Vec::new(),
    })?;

    match output.exit_code {
        0 => Ok(std::str::from_utf8(&output.stdout)
            .ok()
            .and_then(without_dots)),
        OUTSIDE_OF_HOME => Ok(None),
        _ => Err(ControllerError::broken_shell()),
    }
}

pub(super) fn asked<'a>(
    namespace: &str,
    repositories: &'a [Repository],
) -> Result<Vec<&'a Repository>, ControllerError> {
    refuse_an_invalid_namespace(repositories)?;

    if !namespace.is_empty() || repositories.is_empty() {
        chosen(namespace, "", repositories)?;
    }

    Ok(repositories
        .iter()
        .filter(|repository| namespace.is_empty() || namespace == repository.namespace)
        .collect())
}

pub(super) fn refuse_an_invalid_namespace(
    repositories: &[Repository],
) -> Result<(), ControllerError> {
    let invalid = repositories
        .iter()
        .find(|repository| !is_a_namespace(&repository.namespace));

    match invalid {
        Some(repository) => Err(ControllerError::invalid_namespace(
            repository.namespace.escape_debug(),
        )),
        None => Ok(()),
    }
}

pub(super) fn chosen<'a>(
    namespace: &'a str,
    default_namespace: &'a str,
    repositories: &[Repository],
) -> Result<&'a str, ControllerError> {
    refuse_an_invalid_namespace(repositories)?;

    let wanted = if namespace.is_empty() {
        default_namespace
    } else {
        namespace
    };
    let known: Vec<&str> = repositories
        .iter()
        .map(|repository| repository.namespace.as_str())
        .collect();

    if known.is_empty() {
        return Err(ControllerError::no_repositories());
    }

    if wanted.is_empty() {
        return Err(ControllerError::no_namespace());
    }

    if !known.contains(&wanted) {
        return Err(ControllerError::unknown_namespace(wanted, known.join(", ")));
    }

    Ok(wanted)
}

fn identity(resource: &Resource) -> (&'static str, &str) {
    match resource {
        Resource::CronJob(job) => ("cronjob", &job.metadata.name),
        Resource::Repository(repository) => ("repository", &repository.metadata.name),
        Resource::ForgeWorkspace(workspace) => ("forgeworkspace", &workspace.metadata.name),
        Resource::DocSet(set) => ("docset", &set.metadata.name),
        Resource::ExpressionSet(set) => ("expressionset", &set.metadata.name),
        Resource::FileSet(set) => ("fileset", &set.metadata.name),
        Resource::Profile(profile) => ("profile", &profile.metadata.name),
        Resource::Resolver(resolver) => ("resolver", &resolver.metadata.name),
        Resource::ScriptSet(set) => ("scriptset", &set.metadata.name),
    }
}

pub(super) fn cloned_directory_of(document: &TypedDocument<Resource>) -> Option<ClonedDirectory> {
    let (kind, name, spec) = match &document.document {
        Resource::Repository(ClonedRepository { metadata, spec, .. }) => {
            (ClonedKind::Repository, &metadata.name, spec)
        }
        Resource::ForgeWorkspace(ForgeWorkspace { metadata, spec, .. }) => {
            (ClonedKind::ForgeWorkspace, &metadata.name, spec)
        }
        _ => return None,
    };

    Some(ClonedDirectory {
        kind,
        name: name.clone(),
        source: document.path.clone(),
        address: spec.address.clone(),
        path: spec.path.clone(),
    })
}

fn facts_about(resource: &Resource) -> (&'static str, String, Option<String>) {
    let (kind, description) = match resource {
        Resource::FileSet(set) => {
            let directory = format!("files/{}", set.metadata.name);
            let description = format!(
                "Installs each file of {directory} at the same path in your home directory"
            );

            return ("FileSet", description, Some(directory));
        }
        Resource::ScriptSet(set) => {
            let directory = format!("scripts/{}", set.metadata.name);
            let description = format!("Installs each script of {directory} in ~/.local/bin");

            return ("ScriptSet", description, Some(directory));
        }
        Resource::CronJob(job) => {
            let CronJobSpec { schedule, script } = &job.spec;
            let description = format!("Starts the script {script} at {schedule}");

            return ("CronJob", description, None);
        }
        Resource::Repository(repository) => {
            let CloneSpec { address, path } = &repository.spec;
            let description = format!("Clones {address} into ~/{path}");

            return ("Repository", description, None);
        }
        Resource::ForgeWorkspace(workspace) => {
            let CloneSpec { address, path } = &workspace.spec;
            let description = format!("Clones {address} into ~/{path} with forge clone");

            return ("ForgeWorkspace", description, None);
        }
        Resource::DocSet(_) => (
            "DocSet",
            "Your notes. vib never copies them to your home directory",
        ),
        Resource::ExpressionSet(_) => ("ExpressionSet", "Aliases, functions and other shell code"),
        Resource::Profile(_) => ("Profile", "The sets that one type of machine uses"),
        Resource::Resolver(_) => (
            "Resolver",
            "A template that turns a name and a value into shell code",
        ),
    };

    (kind, description.to_string(), None)
}

pub(super) fn text_of(codes: &[ShellCode]) -> String {
    let texts: Vec<&str> = codes.iter().map(|code| code.text.as_str()).collect();

    texts.join("\n")
}

fn entries_of(set: &ExpressionSet) -> impl Iterator<Item = (&str, &str)> {
    let names = set
        .spec
        .arbitrary_keys
        .iter()
        .flatten()
        .map(|name| (name.as_str(), ""));
    let pairs = set.spec.key_values.iter().flatten().flatten();

    names.chain(pairs.map(|(name, value)| (name.as_str(), value.as_str())))
}

fn form_of_resolver(resolver: &Resolver) -> Form<'_> {
    match &resolver.spec {
        ResolverSpec::Fmt(resolver) => Form {
            template: &resolver.fmt.template,
            arguments: resolver
                .fmt
                .fmt_arguments
                .iter()
                .map(String::as_str)
                .collect(),
        },
        ResolverSpec::Plain(_) => Form {
            template: "%s",
            arguments: vec!["key"],
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controller::{
        ResourceController, ResourceControllerPorts, ResourceControllerWithPorts,
    };
    use crate::port::resource_reads::MockResourceReads;
    use crate::types::expression_set_spec::ExpressionSetSpec;
    use crate::types::file_set::FileSet;
    use crate::types::file_set_spec::FileSetSpec;
    use crate::types::fmt_resolver::FmtResolver;
    use crate::types::metadata::Metadata;
    use crate::types::plain_resolver::PlainResolver;
    use crate::types::profile::Profile;
    use crate::types::profile_spec::ProfileSpec;
    use crate::types::script_set::ScriptSet;
    use crate::types::script_set_spec::ScriptSetSpec;
    use crate::types::template::Template;

    fn metadata(name: &str) -> Metadata {
        Metadata {
            annotations: None,
            labels: None,
            name: name.to_string(),
            namespace: None,
        }
    }

    fn reference(name: &str, namespace: Option<&str>) -> Reference {
        Reference {
            name: name.to_string(),
            namespace: namespace.map(str::to_string),
        }
    }

    fn set(name: &str, resolver: Reference, names: &[&str], pairs: &[(&str, &str)]) -> Resource {
        let pair =
            |(name, value): &(&str, &str)| BTreeMap::from([(name.to_string(), value.to_string())]);

        Resource::ExpressionSet(ExpressionSet {
            api_version: String::new(),
            kind: String::new(),
            metadata: metadata(name),
            spec: ExpressionSetSpec {
                arbitrary_keys: Some(names.iter().map(|name| name.to_string()).collect()),
                key_values: Some(pairs.iter().map(pair).collect()),
                resolver_ref: resolver,
            },
        })
    }

    fn profile(name: &str, refs: Vec<Reference>) -> Resource {
        Resource::Profile(Profile {
            api_version: String::new(),
            kind: String::new(),
            metadata: metadata(name),
            spec: ProfileSpec {
                push: false,
                refs,
                shell_file: None,
            },
        })
    }

    fn script_set(name: &str) -> Resource {
        Resource::ScriptSet(ScriptSet {
            api_version: String::new(),
            kind: String::new(),
            metadata: metadata(name),
            spec: ScriptSetSpec {
                comment: "#".to_string(),
                scripts: Vec::new(),
            },
        })
    }

    fn file_set(name: &str) -> Resource {
        Resource::FileSet(FileSet {
            api_version: String::new(),
            kind: String::new(),
            metadata: metadata(name),
            spec: FileSetSpec {
                comment: "none".to_string(),
                writable: None,
            },
        })
    }

    fn resolver(name: &str, spec: ResolverSpec) -> Resource {
        Resource::Resolver(Resolver {
            api_version: String::new(),
            kind: String::new(),
            metadata: metadata(name),
            spec,
        })
    }

    fn built_in(name: &str) -> Reference {
        reference(name, Some(SYSTEM_NAMESPACE))
    }

    fn vib(resources: Vec<Resource>, text: &'static str) -> ResourceControllerWithPorts {
        vib_with_repositories(vec![("private", resources)], text)
    }

    fn vib_with_repositories(
        repositories: Vec<(&'static str, Vec<Resource>)>,
        text: &'static str,
    ) -> ResourceControllerWithPorts {
        let mut reads = MockResourceReads::new();
        reads
            .expect_read_files_in_data_dir()
            .returning(|_| Ok(None));

        for (namespace, resources) in repositories {
            reads
                .expect_read_typed_documents_in_data_dir()
                .withf(move |request| request.path == format!("{namespace}/resources"))
                .returning(move |_| {
                    let document = |document: &Resource| TypedDocument {
                        path: "all.yaml".to_string(),
                        text: text.into(),
                        document: document.clone(),
                    };

                    Ok(resources.iter().map(document).collect())
                });
        }

        ResourceControllerWithPorts::new(ResourceControllerPorts {
            reads: Arc::new(reads),
        })
    }

    fn repositories() -> Vec<Repository> {
        vec![repository("private", "laptop")]
    }

    fn repository(namespace: &str, profile: &str) -> Repository {
        Repository {
            address: None,
            namespace: namespace.to_string(),
            profile: profile.to_string(),
        }
    }

    fn rendered(resources: Vec<Resource>, kind: &str, name: &str) -> Result<String, String> {
        let selection = Selection {
            default_namespace: "private".to_string(),
            force: false,
            kind: kind.to_string(),
            name: name.to_string(),
            namespace: String::new(),
            repositories: repositories(),
        };

        vib(resources, "")
            .render(selection, &mut Failures::default())
            .map(|answer| answer.text)
            .map_err(|error| error.to_string())
    }

    #[test]
    fn render_prints_the_profile_of_each_repository_in_the_order_of_the_config() {
        let resources = |value: &str| {
            vec![
                set("git", built_in("alias"), &[], &[("g", value)]),
                profile("laptop", vec![reference("git", None)]),
            ]
        };
        let rendered = |namespace: &str| {
            let repositories = vec![
                ("private", resources("mine")),
                ("team-a", resources("team")),
            ];

            vib_with_repositories(repositories, "")
                .render(
                    Selection {
                        default_namespace: "private".to_string(),
                        force: false,
                        kind: String::new(),
                        name: String::new(),
                        namespace: namespace.to_string(),
                        repositories: vec![
                            repository("team-a", "laptop"),
                            repository("private", "laptop"),
                        ],
                    },
                    &mut Failures::default(),
                )
                .map(|answer| answer.text)
                .map_err(|error| error.to_string())
        };
        let (team, mine) = (rendered("team-a"), rendered("private"));

        assert!(team.as_ref().is_ok_and(|text| text.contains("team")));
        assert!(mine.as_ref().is_ok_and(|text| text.contains("mine")));
        assert_eq!(
            rendered(""),
            team.and_then(|team| mine.map(|mine| format!("{team}\n{mine}")))
        );
    }

    #[test]
    fn a_name_with_an_empty_kind_is_refused() {
        assert_eq!(
            rendered(Vec::new(), "", "laptop"),
            Err(ControllerError::unknown_kind("", KINDS_OF_RENDER).to_string())
        );
    }

    #[test]
    fn a_set_prints_the_names_without_a_value_first_and_the_kind_ignores_capital_letters() {
        let resources = vec![set(
            "shell",
            built_in("environment"),
            &["FIRST"],
            &[("SECOND", "2"), ("ANOTHER", "3")],
        )];

        assert_eq!(
            rendered(resources, "ExpressionSet", "shell"),
            Ok("FIRST=\"\"\nSECOND=\"2\"\nANOTHER=\"3\"".to_string())
        );
    }

    #[test]
    fn an_empty_set_and_an_empty_profile_print_nothing() {
        assert_eq!(
            rendered(
                vec![set("git", built_in("alias"), &[], &[])],
                "expressionset",
                "git"
            ),
            Ok(String::new())
        );
        assert_eq!(
            rendered(vec![profile("laptop", vec![])], "profile", "laptop"),
            Ok(String::new())
        );
    }

    #[test]
    fn a_set_uses_the_resolvers_of_its_own_repository() {
        let template = Template {
            template: "abbr %s %l".to_string(),
            fmt_arguments: vec!["key".to_string(), "value".to_string()],
        };
        let resources = vec![
            set("git", reference("fish", None), &[], &[("gs", "git status")]),
            set("lines", reference("verbatim", None), &["set -o vi"], &[]),
            resolver(
                "fish",
                ResolverSpec::Fmt(FmtResolver {
                    fmt: template,
                    r#type: "fmt".to_string(),
                }),
            ),
            resolver(
                "verbatim",
                ResolverSpec::Plain(PlainResolver {
                    plain: true,
                    r#type: "plain".to_string(),
                }),
            ),
            profile(
                "laptop",
                vec![reference("lines", None), reference("git", None)],
            ),
        ];

        assert_eq!(
            rendered(resources, "profile", "laptop"),
            Ok("set -o vi\nabbr gs 'git status'".to_string())
        );
    }

    #[test]
    fn a_profile_prints_only_its_expression_sets_and_a_profile_may_have_the_name_of_a_set() {
        let refs = ["scripts", "git", "files"].map(|name| reference(name, None));
        let resources = vec![
            script_set("scripts"),
            set("git", built_in("alias"), &[], &[("gs", "git status")]),
            file_set("files"),
            profile("git", refs.to_vec()),
        ];

        assert_eq!(
            rendered(resources, "profile", "git"),
            Ok("alias gs='git status'".to_string())
        );
    }

    #[test]
    fn a_reference_that_vib_cannot_follow_is_refused_with_the_file_that_holds_it() {
        for (resources, message) in [
            (
                vec![profile("laptop", vec![reference("git", None)])],
                "invalid file all.yaml: cannot find set \"git\"",
            ),
            (
                vec![
                    profile("laptop", vec![reference("git", None)]),
                    set("git", reference("fish", None), &[], &[]),
                ],
                "invalid file all.yaml: cannot find resolver \"fish\"",
            ),
            (
                vec![
                    profile("laptop", vec![reference("git", Some("team"))]),
                    set("git", built_in("alias"), &[], &[]),
                ],
                "invalid file all.yaml: cannot find set \"git\"",
            ),
            (
                vec![
                    profile("laptop", vec![reference("git", None)]),
                    set("git", reference("alias", Some("team")), &[], &[]),
                ],
                "invalid file all.yaml: cannot find resolver \"alias\"",
            ),
        ] {
            assert_eq!(
                rendered(resources, "profile", "laptop"),
                Err(message.to_string())
            );
        }
    }

    #[test]
    fn a_value_that_the_template_cannot_quote_is_refused_with_its_name() {
        let resources = vec![set(
            "shell",
            built_in("environment"),
            &[],
            &[("NOW", "$(date")],
        )];

        assert_eq!(
            rendered(resources, "expressionset", "shell"),
            Err("invalid file all.yaml: entry \"NOW\": missing closing ) for $(".to_string())
        );
    }

    #[test]
    fn a_wrong_kind_a_missing_name_and_a_double_name_are_refused() {
        let twice = vec![profile("laptop", vec![]), profile("laptop", vec![])];

        for (resources, kind, message) in [
            (
                vec![],
                "resolver",
                "cannot render a resolver, only a profile or an expression set",
            ),
            (
                vec![],
                "Aliases",
                "unknown kind \"Aliases\", expected expressionset or profile",
            ),
            (
                vec![],
                "profile",
                "cannot find profile \"laptop\" in namespace \"private\"",
            ),
            (
                twice,
                "profile",
                "invalid file all.yaml: profile \"laptop\" is already defined in all.yaml",
            ),
            (
                vec![],
                "scriptset",
                "cannot render a script set, only a profile or an expression set",
            ),
            (
                vec![],
                "FileSet",
                "cannot render a file set, only a profile or an expression set",
            ),
            (
                vec![
                    set("laptop", built_in("alias"), &[], &[]),
                    script_set("laptop"),
                ],
                "expressionset",
                "invalid file all.yaml: script set \"laptop\" has the same name as the expression set in all.yaml, rename one of them",
            ),
        ] {
            assert_eq!(
                rendered(resources, kind, "laptop"),
                Err(message.to_string())
            );
        }
    }

    fn names_from_get(kind: &str, names: &[&str]) -> Result<Vec<String>, String> {
        let resources = vec![
            set("tools", built_in("alias"), &[], &[]),
            profile("git", vec![]),
            set("git", built_in("alias"), &[], &[]),
        ];
        let query = Query {
            all_namespaces: false,
            default_namespace: "team".to_string(),
            force: false,
            kind: kind.to_string(),
            names: names.iter().map(|name| name.to_string()).collect(),
            namespace: "private".to_string(),
            repositories: repositories(),
        };

        vib(resources, "")
            .get(query, &mut Failures::default())
            .map(|found| {
                found
                    .iter()
                    .map(|resource| identity(resource).1.to_string())
                    .collect()
            })
            .map_err(|error| error.to_string())
    }

    #[test]
    fn get_sorts_the_resources_of_one_kind_by_name_and_keeps_only_the_asked_names() {
        let list = |names: &[&str]| Ok(names.iter().map(|name| name.to_string()).collect());

        assert_eq!(
            names_from_get("ExpressionSet", &[]),
            list(&["git", "tools"])
        );
        assert_eq!(
            names_from_get("expressionset", &["tools", "git"]),
            list(&["git", "tools"])
        );
        assert_eq!(
            names_from_get("expressionset", &["tools"]),
            list(&["tools"])
        );
        assert_eq!(names_from_get("profile", &[]), list(&["git"]));
        assert_eq!(names_from_get("resolver", &[]), list(&[]));
    }

    #[test]
    fn get_refuses_an_unknown_kind_and_each_missing_name_also_beside_a_known_name() {
        assert_eq!(
            names_from_get("aliases", &[]),
            Err(ControllerError::unknown_kind("aliases", KINDS_OF_GET).to_string())
        );
        assert_eq!(
            names_from_get("expressionset", &["git", "kubernetes"]),
            Err("cannot find expression set \"kubernetes\" in namespace \"private\"".to_string())
        );
        assert_eq!(
            names_from_get("profile", &["tools"]),
            Err("cannot find profile \"tools\" in namespace \"private\"".to_string())
        );
        assert_eq!(
            names_from_get("", &[]),
            Err(ControllerError::missing_kind().to_string())
        );
    }

    #[test]
    fn a_namespace_that_the_config_does_not_list_is_refused_with_the_known_ones() {
        let two = vec![
            repository("team-a", "linux"),
            repository("private", "laptop"),
        ];

        assert_eq!(chosen("", "private", &two).ok(), Some("private"));
        assert_eq!(chosen("team-a", "private", &two).ok(), Some("team-a"));

        for (namespace, default_namespace, repositories, message) in [
            (
                "team-b",
                "private",
                two.as_slice(),
                "unknown namespace \"team-b\", expected team-a, private",
            ),
            (
                "",
                "",
                two.as_slice(),
                "no namespace selected, use --namespace or set defaultNamespace in the config file",
            ),
            (
                "private",
                "private",
                &[],
                "no repositories configured, add repositories to the config file",
            ),
        ] {
            assert_eq!(
                chosen(namespace, default_namespace, repositories)
                    .map_err(|error| error.to_string()),
                Err(message.to_string())
            );
        }
    }

    fn search(pattern: &str) -> Search {
        Search {
            default_namespace: "private".to_string(),
            force: false,
            namespace: String::new(),
            pattern: pattern.to_string(),
            repositories: repositories(),
        }
    }

    #[test]
    fn grep_names_the_line_and_refuses_a_file_with_a_mistake() {
        let text = "kind: Profile\nspec:\n  refs:\n    - name: git\n    - name: git\n";
        let grep = |pattern: &str| {
            vib(
                vec![profile("laptop", vec![])],
                "# gs: git status\n# gp: git push\n",
            )
            .grep(search(pattern), &mut Failures::default())
            .map_err(|error| error.to_string())
        };

        let found = FoundLine {
            path: "all.yaml".to_string(),
            line: 2,
            text: "# gp: git push".to_string(),
        };

        assert_eq!(grep("git p.*h$"), Ok(vec![found]));
        assert_eq!(
            grep("git("),
            Err("invalid regular expression \"git(\", unclosed group".to_string())
        );

        assert_eq!(
            vib(vec![profile("laptop", vec![])], text)
                .grep(search("git"), &mut Failures::default())
                .map_err(|error| error.to_string()),
            Err("invalid file all.yaml:5:13: set \"git\" is listed twice".to_string())
        );
    }
}
