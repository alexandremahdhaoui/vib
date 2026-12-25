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

use regex::Regex;

use crate::controller::{ControllerError, ResourceController, ResourceControllerImpl};
use crate::types::expression_set::ExpressionSet;
use crate::types::found_line::FoundLine;
use crate::types::metadata::Metadata;
use crate::types::query::Query;
use crate::types::reference::Reference;
use crate::types::resolver::Resolver;
use crate::types::resolver_spec::ResolverSpec;
use crate::types::resource::Resource;
use crate::types::run::{ReadFile, TypedDocument};
use crate::types::search::Search;
use crate::types::selection::Selection;
use crate::types::shown_metadata::ShownMetadata;
use crate::types::shown_reference::ShownReference;
use crate::types::shown_resource::ShownResource;
use crate::types::shown_spec::ShownSpec;
use crate::types::shown_template::ShownTemplate;
use crate::types::text::Text;
use crate::util::resource_mistakes::{mistakes_in, BUILT_IN_RESOLVERS, SYSTEM_NAMESPACE};
use crate::util::shell_text::filled_template;

const COMMAND: &str = "the command render";
const COMMAND_GET: &str = "the command get";
const KINDS: [&str; 3] = ["expressionset", "profile", "resolver"];

struct Store {
    texts: BTreeMap<String, String>,
    documents: Vec<TypedDocument<Resource>>,
}

struct Form<'a> {
    template: &'a str,
    arguments: Vec<&'a str>,
}

impl ResourceController for ResourceControllerImpl {
    fn get(&self, input: Query) -> Result<Vec<ShownResource>, ControllerError> {
        let kind = input.kind.to_lowercase();

        if !KINDS.contains(&kind.as_str()) {
            return Err(ControllerError::kind_is_unknown(input.kind));
        }

        let store = self.store()?;
        let selected = store.selected(&kind, &input.names)?;

        Ok(selected.into_iter().map(shown).collect())
    }

    fn grep(&self, input: Search) -> Result<Vec<FoundLine>, ControllerError> {
        let pattern = Regex::new(&input.pattern).map_err(|error| {
            let text = error.to_string();
            let reason = text.lines().last().unwrap_or_default();

            ControllerError::pattern_is_wrong(&input.pattern, reason.trim_start_matches("error: "))
        })?;

        let store = self.store()?;
        let lines = store.texts.iter().flat_map(|(path, text)| {
            (1..).zip(text.lines()).map(|(line, text)| FoundLine {
                path: path.clone(),
                line,
                text: text.to_string(),
            })
        });

        Ok(lines.filter(|line| pattern.is_match(&line.text)).collect())
    }

    fn render(&self, input: Selection) -> Result<Text, ControllerError> {
        let kind = input.kind.to_lowercase();

        let text = match kind.as_str() {
            "expressionset" => self.store()?.text_of_set(&input.name, COMMAND)?,
            "profile" => self.store()?.text_of_profile(&input.name)?,
            "resolver" => return Err(ControllerError::kind_has_no_shell_text(kind)),
            _ => return Err(ControllerError::kind_is_unknown(input.kind)),
        };

        Ok(Text { text })
    }
}

impl ResourceControllerImpl {
    fn store(&self) -> Result<Store, ControllerError> {
        let documents = self.reads.read_typed_documents_in_resources_dir()?;
        let mut texts = BTreeMap::new();

        for document in &documents {
            if texts.contains_key(&document.path) {
                continue;
            }

            let path = document.path.clone();
            let file = self.reads.read_file_in_resources_dir(ReadFile { path })?;
            let content = file.map(|file| file.content).unwrap_or_default();
            let text = String::from_utf8_lossy(&content).into_owned();

            if let Some(mistake) = mistakes_in(&text).into_iter().next() {
                let place = format!("{}:{}:{}", document.path, mistake.line, mistake.column);

                return Err(ControllerError::resource_is_wrong(place, mistake.message));
            }

            texts.insert(document.path.clone(), text);
        }

        let store = Store { texts, documents };
        store.refuse_two_resources_with_one_name()?;

        Ok(store)
    }
}

impl Store {
    fn refuse_two_resources_with_one_name(&self) -> Result<(), ControllerError> {
        let mut seen = BTreeMap::new();

        for document in &self.documents {
            let (kind, name) = identity(&document.document);

            if let Some(earlier) = seen.insert((kind, name), &document.path) {
                let reason =
                    format!("{earlier} already holds the {kind} {name}, rename one of them");

                return Err(ControllerError::resource_is_wrong(&document.path, reason));
            }
        }

        Ok(())
    }

    fn selected(&self, kind: &str, names: &[String]) -> Result<Vec<&Resource>, ControllerError> {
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
            return Err(ControllerError::resource_is_unknown(
                kind,
                missing,
                COMMAND_GET,
            ));
        }

        let is_asked = |name: &str| names.is_empty() || names.iter().any(|other| other == name);

        Ok(by_name
            .into_iter()
            .filter(|(name, _)| is_asked(name))
            .map(|(_, resource)| resource)
            .collect())
    }

    fn text_of_profile(&self, name: &str) -> Result<String, ControllerError> {
        let (place, profile) = self
            .documents
            .iter()
            .find_map(|document| match &document.document {
                Resource::Profile(profile) if profile.metadata.name == name => {
                    Some((&document.path, profile))
                }
                _ => None,
            })
            .ok_or_else(|| ControllerError::resource_is_unknown("profile", name, COMMAND))?;

        let mut texts = Vec::new();

        for reference in &profile.spec.refs {
            if let Some(namespace) = &reference.namespace {
                return Err(ControllerError::namespace_is_not_read(namespace, place));
            }

            texts.push(self.text_of_set(&reference.name, place)?);
        }

        Ok(texts.join("\n"))
    }

    fn text_of_set(&self, name: &str, asked_by: &str) -> Result<String, ControllerError> {
        let (place, set) = self
            .documents
            .iter()
            .find_map(|document| match &document.document {
                Resource::ExpressionSet(set) if set.metadata.name == name => {
                    Some((&document.path, set))
                }
                _ => None,
            })
            .ok_or_else(|| ControllerError::resource_is_unknown("expressionset", name, asked_by))?;

        let form = self.form_of(&set.spec.resolver_ref, place)?;

        let lines: Result<Vec<String>, ControllerError> = entries_of(set)
            .map(|(name, value)| {
                form.text_of(name, value).map_err(|reason| {
                    ControllerError::resource_is_wrong(
                        place,
                        format!("in the entry {name} {reason}"),
                    )
                })
            })
            .collect();

        Ok(lines?.join("\n"))
    }

    fn form_of<'a>(
        &'a self,
        reference: &'a Reference,
        place: &str,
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
            Some(other) => return Err(ControllerError::namespace_is_not_read(other, place)),
        };

        form.ok_or_else(|| ControllerError::resource_is_unknown("resolver", &reference.name, place))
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

fn identity(resource: &Resource) -> (&'static str, &str) {
    match resource {
        Resource::ExpressionSet(set) => ("expressionset", &set.metadata.name),
        Resource::Profile(profile) => ("profile", &profile.metadata.name),
        Resource::Resolver(resolver) => ("resolver", &resolver.metadata.name),
    }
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

fn shown(resource: &Resource) -> ShownResource {
    let (api_version, kind, metadata, spec) = match resource {
        Resource::ExpressionSet(set) => {
            let spec = ShownSpec {
                arbitrary_keys: set.spec.arbitrary_keys.clone(),
                key_values: set.spec.key_values.clone(),
                resolver_ref: Some(shown_reference(&set.spec.resolver_ref)),
                ..empty_spec()
            };

            (&set.api_version, &set.kind, &set.metadata, spec)
        }
        Resource::Profile(profile) => {
            let spec = ShownSpec {
                refs: Some(profile.spec.refs.iter().map(shown_reference).collect()),
                ..empty_spec()
            };

            (&profile.api_version, &profile.kind, &profile.metadata, spec)
        }
        Resource::Resolver(resolver) => (
            &resolver.api_version,
            &resolver.kind,
            &resolver.metadata,
            shown_resolver_spec(&resolver.spec),
        ),
    };

    ShownResource {
        api_version: api_version.clone(),
        kind: kind.clone(),
        metadata: shown_metadata(metadata),
        spec,
    }
}

fn shown_resolver_spec(spec: &ResolverSpec) -> ShownSpec {
    match spec {
        ResolverSpec::Fmt(resolver) => ShownSpec {
            fmt: Some(ShownTemplate {
                fmt_arguments: resolver.fmt.fmt_arguments.clone(),
                template: resolver.fmt.template.clone(),
            }),
            r#type: Some(resolver.r#type.clone()),
            ..empty_spec()
        },
        ResolverSpec::Plain(resolver) => ShownSpec {
            plain: Some(resolver.plain),
            r#type: Some(resolver.r#type.clone()),
            ..empty_spec()
        },
    }
}

fn shown_metadata(metadata: &Metadata) -> ShownMetadata {
    ShownMetadata {
        annotations: metadata.annotations.clone(),
        labels: metadata.labels.clone(),
        name: metadata.name.clone(),
    }
}

fn shown_reference(reference: &Reference) -> ShownReference {
    ShownReference {
        name: reference.name.clone(),
        namespace: reference.namespace.clone(),
    }
}

fn empty_spec() -> ShownSpec {
    ShownSpec {
        arbitrary_keys: None,
        fmt: None,
        key_values: None,
        plain: None,
        refs: None,
        resolver_ref: None,
        r#type: None,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::controller::ResourceControllerPorts;
    use crate::port::resource_reads::MockResourceReads;
    use crate::types::expression_set_spec::ExpressionSetSpec;
    use crate::types::fmt_resolver::FmtResolver;
    use crate::types::plain_resolver::PlainResolver;
    use crate::types::profile::Profile;
    use crate::types::profile_spec::ProfileSpec;
    use crate::types::run::FileContent;
    use crate::types::template::Template;

    fn metadata(name: &str) -> Metadata {
        Metadata {
            annotations: None,
            labels: None,
            name: name.to_string(),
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
            spec: ProfileSpec { refs },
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

    fn vib(resources: Vec<Resource>, text: &'static str) -> ResourceControllerImpl {
        let mut reads = MockResourceReads::new();

        reads
            .expect_read_typed_documents_in_resources_dir()
            .returning(move || {
                let document = |document: &Resource| TypedDocument {
                    path: "all.yaml".to_string(),
                    document: document.clone(),
                };

                Ok(resources.iter().map(document).collect())
            });

        reads
            .expect_read_file_in_resources_dir()
            .returning(move |_| {
                Ok(Some(FileContent {
                    mode: 0o644,
                    content: text.as_bytes().to_vec(),
                }))
            });

        ResourceControllerImpl::new(ResourceControllerPorts {
            reads: Arc::new(reads),
        })
    }

    fn rendered(resources: Vec<Resource>, kind: &str, name: &str) -> Result<String, String> {
        let selection = Selection {
            kind: kind.to_string(),
            name: name.to_string(),
        };

        vib(resources, "")
            .render(selection)
            .map(|answer| answer.text)
            .map_err(|error| error.to_string())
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
    fn a_reference_that_vib_cannot_follow_is_refused_with_the_file_that_holds_it() {
        for (resources, message) in [
            (
                vec![profile("laptop", vec![reference("git", None)])],
                "no resource file holds the expressionset \"git\", and all.yaml asks for it",
            ),
            (
                vec![
                    profile("laptop", vec![reference("git", None)]),
                    set("git", reference("fish", None), &[], &[]),
                ],
                "no resource file holds the resolver \"fish\", and all.yaml asks for it",
            ),
            (
                vec![profile("laptop", vec![reference("git", Some("team"))])],
                "the namespace \"team\" in all.yaml is not read, one run of vib reads one repository, so copy the resource into your repository and leave the key namespace out, or choose the other namespace with --namespace",
            ),
            (
                vec![
                    profile("laptop", vec![reference("git", None)]),
                    set("git", reference("fish", Some("team")), &[], &[]),
                ],
                "the namespace \"team\" in all.yaml is not read, one run of vib reads one repository, so copy the resource into your repository and leave the key namespace out, or choose the other namespace with --namespace",
            ),
        ] {
            assert_eq!(rendered(resources, "profile", "laptop"), Err(message.to_string()));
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
            Err("a resource file holds a mistake at all.yaml, in the entry NOW the value opens $( and never closes it".to_string())
        );
    }

    #[test]
    fn a_wrong_kind_a_missing_name_and_a_double_name_are_refused() {
        let twice = vec![profile("laptop", vec![]), profile("laptop", vec![])];

        for (resources, kind, message) in [
            (vec![], "resolver", "the kind resolver has no shell text, write expressionset or profile"),
            (vec![], "Aliases", "the kind \"Aliases\" is unknown, the kinds are expressionset, profile and resolver"),
            (vec![], "profile", "no resource file holds the profile \"laptop\", and the command render asks for it"),
            (twice, "profile", "a resource file holds a mistake at all.yaml, all.yaml already holds the profile laptop, rename one of them"),
        ] {
            assert_eq!(rendered(resources, kind, "laptop"), Err(message.to_string()));
        }
    }

    fn names_from_get(kind: &str, names: &[&str]) -> Result<Vec<String>, String> {
        let resources = vec![
            set("tools", built_in("alias"), &[], &[]),
            profile("git", vec![]),
            set("git", built_in("alias"), &[], &[]),
        ];
        let query = Query {
            kind: kind.to_string(),
            names: names.iter().map(|name| name.to_string()).collect(),
        };

        vib(resources, "")
            .get(query)
            .map(|found| {
                found
                    .into_iter()
                    .map(|resource| resource.metadata.name)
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
            Err("the kind \"aliases\" is unknown, the kinds are expressionset, profile and resolver".to_string())
        );
        assert_eq!(
            names_from_get("expressionset", &["git", "kubernetes"]),
            Err("no resource file holds the expressionset \"kubernetes\", and the command get asks for it".to_string())
        );
        assert_eq!(
            names_from_get("profile", &["tools"]),
            Err(
                "no resource file holds the profile \"tools\", and the command get asks for it"
                    .to_string()
            )
        );
    }

    #[test]
    fn grep_names_the_line_and_refuses_a_file_with_a_mistake() {
        let text = "kind: Profile\nspec:\n  refs:\n    - name: git\n    - name: git\n";
        let grep = |pattern: &str| {
            vib(
                vec![profile("laptop", vec![])],
                "gs: git status\ngp: git push\n",
            )
            .grep(Search {
                pattern: pattern.to_string(),
            })
            .map_err(|error| error.to_string())
        };

        let found = FoundLine {
            path: "all.yaml".to_string(),
            line: 2,
            text: "gp: git push".to_string(),
        };

        assert_eq!(grep("git p.*h$"), Ok(vec![found]));
        assert_eq!(
            grep("git("),
            Err("the pattern \"git(\" is no regular expression, unclosed group".to_string())
        );

        assert_eq!(
            vib(vec![profile("laptop", vec![])], text)
                .grep(Search { pattern: "git".to_string() })
                .map_err(|error| error.to_string()),
            Err("a resource file holds a mistake at all.yaml:5:13, the profile names the set git twice, remove this entry".to_string())
        );
    }
}
