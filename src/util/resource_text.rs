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

use rust_lsp_common::types::document::Place;
use rust_lsp_common::types::node::Node;
use rust_lsp_common::util::yaml::{self, SyntaxError};

pub struct ResourceText {
    pub resources: Vec<Resource>,
    pub syntax_mistake: Option<SyntaxError>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Word {
    pub value: String,
    pub place: Place,
}

pub struct Resource {
    pub kind: String,
    pub name: Option<Word>,
    pub namespace: Option<Word>,
    pub spec: Spec,
}

pub struct Spec {
    pub address: Option<Word>,
    pub path: Option<Word>,
    pub resolver_ref: Option<Reference>,
    pub arbitrary_keys: Vec<Word>,
    pub key_values: Vec<Entry>,
    pub refs: Vec<Reference>,
    pub fmt: Option<Template>,
    pub schedule: Option<Word>,
    pub script: Option<Word>,
    pub scripts: Vec<Word>,
    pub shell_file: Option<Word>,
}

pub struct Entry {
    pub place: Place,
    pub pairs: Vec<(Word, Word)>,
}

pub struct Reference {
    pub name: Word,
    pub namespace: Option<Word>,
}

pub struct Template {
    pub template: Word,
    pub arguments: Vec<String>,
}

pub fn read(text: &str) -> ResourceText {
    let parsed = yaml::parse(text);

    ResourceText {
        resources: parsed.documents.iter().map(resource).collect(),
        syntax_mistake: parsed.error,
    }
}

fn resource(document: &Node) -> Resource {
    let start = document.first_place().unwrap_or(Place::START);
    let kind = document.get("kind").and_then(Node::text);
    let spec = document.get("spec");
    let part = |key: &str| spec.and_then(|spec| spec.get(key));
    let metadata = |key: &str| document.get("metadata").and_then(|node| node.get(key));
    let key_values = spec
        .map_or(&[][..], Node::entries)
        .iter()
        .find(|(key, _)| key.text() == Some("keyValues"))
        .and_then(|(key, _)| key.place);

    Resource {
        kind: kind.unwrap_or_default().to_string(),
        name: word(metadata("name"), start),
        namespace: word(metadata("namespace"), start),
        spec: Spec {
            address: word(part("address"), start),
            path: word(part("path"), start),
            resolver_ref: reference(part("resolverRef"), start),
            arbitrary_keys: words(part("arbitraryKeys"), start),
            key_values: items(part("keyValues"))
                .iter()
                .map(|node| entry(node, key_values.unwrap_or(start)))
                .collect(),
            refs: items(part("refs"))
                .iter()
                .filter_map(|node| reference(Some(node), start))
                .collect(),
            fmt: template(part("fmt"), start),
            schedule: word(part("schedule"), start),
            script: word(part("script"), start),
            scripts: items(part("scripts"))
                .iter()
                .filter_map(|script| word(script.get("name"), start))
                .collect(),
            shell_file: word(part("shellFile"), start),
        },
    }
}

fn entry(node: &Node, around: Place) -> Entry {
    let place = node.first_place().unwrap_or(around);
    let pair = |(key, value): &(Node, Node)| {
        let key = word(Some(key), place)?;
        let value = word(Some(value), key.place)?;

        Some((key, value))
    };

    Entry {
        place,
        pairs: node.entries().iter().filter_map(pair).collect(),
    }
}

fn reference(node: Option<&Node>, around: Place) -> Option<Reference> {
    Some(Reference {
        name: word(node?.get("name"), around)?,
        namespace: word(node?.get("namespace"), around),
    })
}

fn template(node: Option<&Node>, around: Place) -> Option<Template> {
    let arguments = words(node?.get("fmtArguments"), around);

    Some(Template {
        template: word(node?.get("template"), around)?,
        arguments: arguments.into_iter().map(|word| word.value).collect(),
    })
}

fn words(list: Option<&Node>, around: Place) -> Vec<Word> {
    items(list)
        .iter()
        .filter_map(|node| word(Some(node), around))
        .collect()
}

fn items(list: Option<&Node>) -> &[Node] {
    list.map_or(&[], Node::items)
}

fn word(node: Option<&Node>, around: Place) -> Option<Word> {
    let node = node?;

    Some(Word {
        value: node.text()?.to_string(),
        place: node.place.unwrap_or(around),
    })
}
