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

#[derive(Debug, PartialEq)]
pub struct WrittenResource {
    pub kind: String,
    pub name: String,
    pub path: String,
}

pub fn resources_written_in(path: &str, text: &str) -> Vec<WrittenResource> {
    let lines: Vec<&str> = text.lines().collect();

    lines
        .split(|line| line.trim_end() == "---")
        .filter_map(|document| {
            let kind = document.iter().find_map(|line| value_of("kind", line))?;
            let metadata = document
                .iter()
                .skip_while(|line| line.trim_end() != "metadata:")
                .skip(1)
                .take_while(|line| line.starts_with(' ') || line.is_empty());
            let name = metadata
                .map(|line| line.trim_start())
                .find_map(|line| value_of("name", line))?;

            Some(WrittenResource {
                kind: kind.to_lowercase(),
                name: name.to_string(),
                path: path.to_string(),
            })
        })
        .collect()
}

const KINDS_OF_SETS: [&str; 3] = ["expressionset", "fileset", "scriptset"];

pub fn group_of(kind: &str) -> &str {
    if KINDS_OF_SETS.contains(&kind) {
        "set"
    } else {
        kind
    }
}

pub fn readable(kind: &str) -> &str {
    match kind {
        "expressionset" => "expression set",
        "fileset" => "file set",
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

fn value_of<'a>(key: &str, line: &'a str) -> Option<&'a str> {
    let value = line.strip_prefix(key)?.strip_prefix(':')?;
    let value = value.split_once(" #").map_or(value, |(value, _)| value);

    Some(value.trim().trim_matches(['"', '\'']))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(text: &str) -> Vec<(String, String)> {
        resources_written_in("a.yaml", text)
            .into_iter()
            .map(|found| (found.kind, found.name))
            .collect()
    }

    #[test]
    fn each_document_of_a_file_gives_its_kind_and_its_name_also_when_the_rest_is_invalid() {
        let text = "kind: Profile\nmetadata:\n  labels:\n    a: b\n  name: \"laptop\" # mine\nspec: [\n---\nmetadata:\n\n  name: git\nspec:\n  name: other\nkind: ExpressionSet\n";

        assert_eq!(
            names(text),
            [
                ("profile".to_string(), "laptop".to_string()),
                ("expressionset".to_string(), "git".to_string())
            ]
        );
    }

    #[test]
    fn a_document_without_a_kind_or_a_name_is_no_resource() {
        for text in [
            "",
            "kind: Profile\nspec:\n  name: a\n",
            "metadata:\n  name: a\n",
            "kind: Profile\nmetadata:\nspec:\n  name: a\n",
        ] {
            assert_eq!(names(text), [], "{text}");
        }
    }
}
