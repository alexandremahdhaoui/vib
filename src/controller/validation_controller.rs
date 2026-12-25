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

use crate::controller::{ControllerError, ValidationController, ValidationControllerImpl};
use crate::types::document::Document;
use crate::types::finding::Finding;
use crate::util::resource_mistakes::mistakes_in;

impl ValidationController for ValidationControllerImpl {
    fn lint(&self, input: Document) -> Result<Vec<Finding>, ControllerError> {
        let already_refused_by_the_schema = Vec::new();
        let mistakes = mistakes_in(&input.text).unwrap_or(already_refused_by_the_schema);

        let findings = mistakes.into_iter().map(|mistake| Finding {
            path: input.path.clone(),
            line: mistake.line,
            column: mistake.column,
            end_column: mistake.end_column,
            rule: mistake.rule.to_string(),
            message: mistake.message,
        });

        Ok(findings.collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controller::ValidationControllerPorts;

    #[test]
    fn a_mistake_becomes_a_finding_of_the_file_that_the_editor_shows() {
        let document = Document {
            path: "/home/ada/resources/laptop.yaml".to_string(),
            text: "kind: Profile\nspec:\n  refs:\n    - name: git\n    - name: git\n".to_string(),
        };

        let findings = ValidationControllerImpl::new(ValidationControllerPorts {})
            .lint(document)
            .map_err(|error| error.to_string());

        let finding = Finding {
            path: "/home/ada/resources/laptop.yaml".to_string(),
            line: 5,
            column: 13,
            end_column: 16,
            rule: "repeated-set".to_string(),
            message: "the profile names the set git twice, remove this entry".to_string(),
        };

        assert_eq!(findings, Ok(vec![finding]));
    }

    #[test]
    fn a_text_that_the_schema_refuses_gives_no_second_message() {
        for text in [
            "kind: [",
            "kind: Profile\n",
            "kind: Profile\nspec:\n  refs: git\n",
        ] {
            let document = Document {
                path: "laptop.yaml".to_string(),
                text: text.to_string(),
            };

            let findings = ValidationControllerImpl::new(ValidationControllerPorts {})
                .lint(document)
                .map_err(|error| error.to_string());

            assert_eq!(findings, Ok(Vec::new()), "{text}");
        }
    }
}
