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

pub const WITH_EXTGLOB: &str = "-O extglob";

pub const WITHOUT_EXTGLOB: &str = "";

pub const ADVICE_FOR_EXTGLOB: &str = ". A pattern such as !(a) works only after shopt -s extglob, add this command as a plain entry to an earlier set of the profile";

pub const FIRST_MISTAKE_OF_EACH_CODE: &str = r#"options=$1
shift
for code do
  printf '%s\0' "$(LC_ALL=C bash $options -n -c -- "$code" 2>&1 | head -n 1)"
done"#;

pub const FIRST_MISTAKE_OF_ALL_CODES_TOGETHER: &str = r#"options=$1
shift
printf '%s\0' "$(printf '%s\n' "$@" | LC_ALL=C bash $options -n 2>&1 | head -n 1)""#;

pub fn mistakes_printed_by(output: &[u8]) -> Vec<Option<String>> {
    let printed = String::from_utf8_lossy(output);
    let mut parts: Vec<&str> = printed.split('\0').collect();
    parts.pop();

    parts
        .into_iter()
        .map(|part| {
            let reason = part.find("line ").map_or(part, |start| &part[start..]);

            (!reason.is_empty()).then(|| reason.to_string())
        })
        .collect()
}

pub fn turns_on_extglob(code: &str) -> bool {
    code.lines().any(|line| {
        let words: Vec<&str> = line
            .split([' ', '\t', ';'])
            .filter(|word| !word.is_empty())
            .collect();

        words.starts_with(&["shopt", "-s"]) && words.contains(&"extglob")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_code_has_one_answer_and_a_mistake_starts_with_its_line() {
        assert_eq!(
            mistakes_printed_by(b"bash: -c: line 2: syntax error\0\0sh: 1: bash: not found\0"),
            [
                Some("line 2: syntax error".to_string()),
                None,
                Some("sh: 1: bash: not found".to_string()),
            ]
        );
    }

    #[test]
    fn a_shell_that_prints_nothing_gives_no_answer() {
        assert!(mistakes_printed_by(b"").is_empty());
    }

    #[test]
    fn only_the_command_shopt_turns_on_extglob() {
        for (code, expected) in [
            ("shopt -s extglob", true),
            ("true\n  shopt -s globstar extglob; true", true),
            ("shopt -u extglob", false),
            ("# shopt -s extglob", false),
            ("shopt -s globstar", false),
        ] {
            assert_eq!(turns_on_extglob(code), expected, "{code}");
        }
    }
}
