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

use super::resource_text::read;
use super::written_resource::resources_written_in;

#[derive(Debug, PartialEq)]
pub struct AppliedResource {
    pub kind: String,
    pub name: String,
    pub text: String,
}

pub struct FileWithNeighbors {
    pub path: String,
}

pub fn applied_resources(text: &str) -> Vec<AppliedResource> {
    let named = |text: String| {
        let resources = resources_written_in("", &read(&text).resources);

        resources.into_iter().map(move |resource| AppliedResource {
            kind: resource.kind,
            name: resource.name,
            text: text.clone(),
        })
    };

    if read(text).resources.len() == 1 {
        return named(text.to_string()).collect();
    }

    documents_in(text).into_iter().flat_map(named).collect()
}

fn documents_in(text: &str) -> Vec<String> {
    let mut documents = vec![String::new()];

    for line in text.split_inclusive('\n') {
        let after_the_mark = line
            .strip_prefix("---")
            .filter(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace));

        match (after_the_mark, documents.last_mut()) {
            (None, Some(document)) => document.push_str(line),
            (rest, _) => documents.push(rest.unwrap_or_default().trim_start().to_string()),
        }
    }

    documents
}

impl AppliedResource {
    pub fn path_among(&self, files: &[(String, String)]) -> Result<String, FileWithNeighbors> {
        let new_path = format!("{}.{}.yaml", self.kind, self.name);
        let defines_it = |text: &str| {
            resources_written_in("", &read(text).resources)
                .iter()
                .any(|other| other.kind == self.kind && other.name == self.name)
        };
        let present = files
            .iter()
            .find(|(_, text)| defines_it(text))
            .or_else(|| files.iter().find(|(path, _)| *path == new_path));

        match present {
            None => Ok(new_path),
            Some((path, text)) if read(text).resources.len() == 1 && defines_it(text) => {
                Ok(path.clone())
            }
            Some((path, _)) => Err(FileWithNeighbors { path: path.clone() }),
        }
    }

    pub fn directory_of_files(&self) -> Option<String> {
        match self.kind.as_str() {
            "fileset" => Some(format!("files/{}", self.name)),
            "scriptset" => Some(format!("scripts/{}", self.name)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIT: &str = "# My aliases\nkind: ExpressionSet\nmetadata:\n  name: git\n";

    const LAPTOP: &str = "kind: Profile\nmetadata:\n  name: laptop\n";

    fn resource(kind: &str, name: &str, text: &str) -> AppliedResource {
        AppliedResource {
            kind: kind.to_string(),
            name: name.to_string(),
            text: text.to_string(),
        }
    }

    #[test]
    fn one_resource_keeps_the_complete_text_and_several_resources_get_their_own_text() {
        let alone = format!("---\n{GIT}");
        let block = "kind: Profile\nmetadata:\n  name: text\nspec: |\n  a\n  ---\n  b\n";

        for (text, expected) in [
            (
                alone.as_str(),
                vec![resource("expressionset", "git", &alone)],
            ),
            (
                &format!("# License\n---\n{GIT}--- # Second\n{LAPTOP}---\n---\n{block}---"),
                vec![
                    resource("expressionset", "git", GIT),
                    resource("profile", "laptop", &format!("# Second\n{LAPTOP}")),
                    resource("profile", "text", block),
                ],
            ),
            ("", vec![]),
            ("# Only a comment\n", vec![]),
        ] {
            assert_eq!(applied_resources(text), expected, "{text}");
        }
    }

    #[test]
    fn a_resource_stays_in_its_file_and_never_replaces_a_neighbor() {
        let file = |path: &str, text: &str| (path.to_string(), text.to_string());
        let git = resource("expressionset", "git", GIT);
        let both = format!("{GIT}---\n{LAPTOP}");

        for (files, expected) in [
            (vec![], Ok("expressionset.git.yaml")),
            (vec![file("mine.yaml", GIT)], Ok("mine.yaml")),
            (
                vec![file("mine.yaml", LAPTOP)],
                Ok("expressionset.git.yaml"),
            ),
            (vec![file("all.yaml", &both)], Err("all.yaml")),
            (
                vec![file("expressionset.git.yaml", LAPTOP)],
                Err("expressionset.git.yaml"),
            ),
        ] {
            let path = git.path_among(&files).map_err(|file| file.path);

            assert_eq!(path, expected.map(str::to_string).map_err(str::to_string));
        }
    }
}
