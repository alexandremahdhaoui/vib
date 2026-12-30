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

pub const LOADER: &str = ".local/state/vib/shell.sh";

const DIRECTORY: &str = ".local/state/vib/shell";

const SIGNS_WITH_A_MEANING_IN_DOUBLE_QUOTES: [char; 4] = ['\\', '"', '$', '`'];

pub fn path_of(namespace: &str) -> String {
    format!("{DIRECTORY}/{namespace}.sh")
}

pub fn source_of(namespace: &str) -> String {
    format!("{namespace}/resources")
}

pub fn content_of(namespace: &str, code: &str) -> String {
    let source = source_of(namespace);

    format!("# Managed by vib. Source: {source}\n{code}\n")
}

pub fn loader_of<'a>(config: &str, namespaces: impl Iterator<Item = &'a str>) -> String {
    let parts = namespaces.map(|namespace| {
        let path = escaped(&path_of(namespace));

        format!("  if [ -r \"$HOME/{path}\" ]; then\n    . \"$HOME/{path}\"\n  fi\n")
    });
    let bash_reads_all_lines_before_an_alias_exists: String = parts.collect();

    format!(
        "# Managed by vib. Source: {config}\n{{\n{bash_reads_all_lines_before_an_alias_exists}}}\n"
    )
}

fn escaped(path: &str) -> String {
    let mut escaped = String::new();

    for letter in path.chars() {
        if SIGNS_WITH_A_MEANING_IN_DOUBLE_QUOTES.contains(&letter) {
            escaped.push('\\');
        }

        escaped.push(letter);
    }

    escaped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_loader_reads_each_repository_in_the_order_of_the_config() {
        assert_eq!(
            loader_of("a.yaml", ["team", "a$b"].into_iter()),
            r#"# Managed by vib. Source: a.yaml
{
  if [ -r "$HOME/.local/state/vib/shell/team.sh" ]; then
    . "$HOME/.local/state/vib/shell/team.sh"
  fi
  if [ -r "$HOME/.local/state/vib/shell/a\$b.sh" ]; then
    . "$HOME/.local/state/vib/shell/a\$b.sh"
  fi
}
"#
        );
    }

    #[test]
    fn the_file_of_a_repository_names_its_source() {
        assert_eq!(
            content_of("team", "alias a='b'"),
            "# Managed by vib. Source: team/resources\nalias a='b'\n"
        );
    }
}
