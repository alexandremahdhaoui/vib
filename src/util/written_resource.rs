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

use super::resource_text::Resource;

#[derive(Debug, PartialEq)]
pub struct WrittenResource {
    pub kind: String,
    pub name: String,
    pub path: String,
}

pub fn resources_written_in(path: &str, resources: &[Resource]) -> Vec<WrittenResource> {
    resources
        .iter()
        .filter_map(|resource| {
            Some(WrittenResource {
                kind: resource.kind.to_lowercase(),
                name: resource.name.as_ref()?.value.clone(),
                path: path.to_string(),
            })
        })
        .collect()
}

pub const KINDS: [&str; 9] = [
    "cronjob",
    "docset",
    "expressionset",
    "fileset",
    "forgeworkspace",
    "profile",
    "repository",
    "resolver",
    "scriptset",
];

pub fn doc_set_in_a_profile(name: &str) -> String {
    format!("cannot use the doc set \"{name}\" in a profile, because vib does not install notes")
}

pub fn group_of(kind: &str) -> &str {
    if kind.ends_with("set") || matches!(kind, "cronjob" | "forgeworkspace" | "repository") {
        "set"
    } else {
        kind
    }
}

pub fn readable(kind: &str) -> &str {
    match kind {
        "cronjob" => "cron job",
        "docset" => "doc set",
        "expressionset" => "expression set",
        "fileset" => "file set",
        "forgeworkspace" => "forge workspace",
        "scriptset" => "script set",
        _ => kind,
    }
}

pub fn same_name(kind: &str, name: &str, other: &str, earlier: &str) -> String {
    let (kind, other) = (readable(kind), readable(other));

    if kind == other {
        format!("{kind} \"{name}\" is already defined in {earlier}")
    } else {
        format!(
            "{kind} \"{name}\" has the same name as the {other} in {earlier}, rename one of them"
        )
    }
}

#[cfg(test)]
mod tests {
    use super::super::resource_text::read;
    use super::*;

    fn names(text: &str) -> Vec<(String, String)> {
        resources_written_in("a.yaml", &read(text).resources)
            .into_iter()
            .map(|found| (found.kind, found.name))
            .collect()
    }

    #[test]
    fn a_name_is_found_in_each_form_of_yaml() {
        for text in [
            "kind: FileSet\nmetadata: # mine\n  name: tools # mine\n",
            "kind: FileSet\nmetadata:\n  labels:\n    name: other\n  name: tools\n",
            "kind: FileSet\nmetadata: {name: tools}\n",
            "{\"kind\": \"FileSet\", \"metadata\": {\"name\": \"tools\"}}",
            "\"kind\": FileSet\n'metadata':\n  \"name\": tools\n",
            "kind : FileSet\nmetadata:\n  name : tools\n",
            "kind: FileSet\nmetadata:\n  name: !!str tools\n",
            "kind: FileSet\nmetadata:\n  name: &n tools\n",
            "kind: FileSet\nmetadata:\n  name: >-\n    tools\n",
            "kind: FileSet\nmetadata:\n  name:\n    tools\n",
            "kind: FileSet\nmetadata:\n  name: \"t\\u006fols\"\n",
            "metadata:\n  name: tools\nkind: FileSet\nspec: [\n",
        ] {
            let tools = ("fileset".to_string(), "tools".to_string());

            assert_eq!(names(text), [tools], "{text}");
        }
    }

    #[test]
    fn each_document_of_a_file_gives_its_name() {
        let text = "kind: Profile\nmetadata:\n  name: laptop\n--- # second\nkind: FileSet\nmetadata:\n  name: tools\n";

        assert_eq!(
            names(text),
            [
                ("profile".to_string(), "laptop".to_string()),
                ("fileset".to_string(), "tools".to_string())
            ]
        );
    }

    #[test]
    fn a_document_without_a_name_is_no_resource() {
        for text in [
            "",
            "kind: Profile\nspec:\n  name: a\n",
            "kind: Profile\nmetadata:\nspec:\n  name: a\n",
        ] {
            assert_eq!(names(text), [], "{text}");
        }
    }
}
