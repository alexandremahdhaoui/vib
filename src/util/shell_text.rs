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

const WORDS_BEFORE_A_COMMAND: [&str; 7] = ["do", "elif", "else", "if", "then", "until", "while"];

#[derive(Clone, Copy, PartialEq)]
enum Open {
    Parenthesis,
    Case,
    DoubleQuote,
}

pub fn single_quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

pub fn double_quoted(text: &str) -> Result<String, String> {
    let mut quoted = String::from("\"");
    let mut rest = text;

    while let Some(letter) = rest.chars().next() {
        let length = if rest.starts_with("$(") {
            length_of_substitution(rest)?
        } else {
            letter.len_utf8()
        };

        if matches!(letter, '"' | '\\') {
            quoted.push('\\');
        }

        quoted.push_str(&rest[..length]);
        rest = &rest[length..];
    }

    Ok(quoted + "\"")
}

fn length_of_substitution(text: &str) -> Result<usize, String> {
    let unclosed = || "the value opens $( and never closes it".to_string();
    let mut open = vec![Open::Parenthesis];
    let mut at = 2;
    let mut starts_a_command = true;

    while let Some(state) = open.last().copied() {
        let rest = &text[at..];
        let letter = rest.chars().next().ok_or_else(unclosed)?;
        let mut length = letter.len_utf8();

        match letter {
            '\\' => length += rest[1..].chars().next().ok_or_else(unclosed)?.len_utf8(),
            '"' if state == Open::DoubleQuote => {
                open.pop();
            }
            '$' if rest.starts_with("$(") => {
                open.push(Open::Parenthesis);
                length = 2;
            }
            _ if state == Open::DoubleQuote => {}
            '"' => open.push(Open::DoubleQuote),
            '\'' => length = 2 + rest[1..].find('\'').ok_or_else(unclosed)?,
            '#' if text[..at].ends_with([' ', '\t', '\n', ';', '(', ')', '|', '&']) => {
                length = rest.find('\n').ok_or_else(unclosed)?;
            }
            '(' => open.push(Open::Parenthesis),
            ')' if state == Open::Parenthesis => {
                open.pop();
            }
            _ => {}
        }

        let word = first_word(rest);

        if state != Open::DoubleQuote && !word.is_empty() {
            length = word.len();

            match word {
                "case" if starts_a_command => open.push(Open::Case),
                "esac" if starts_a_command && state == Open::Case => {
                    open.pop();
                }
                _ => {}
            }
        }

        if !matches!(letter, ' ' | '\t') {
            let opens = rest.starts_with("$(")
                || matches!(letter, ';' | '|' | '&' | '(' | ')' | '\n' | '{' | '!');
            starts_a_command = opens || starts_a_command && WORDS_BEFORE_A_COMMAND.contains(&word);
        }

        at += length;
    }

    Ok(at)
}

fn first_word(text: &str) -> &str {
    let end = text.find(|letter: char| {
        !letter.is_alphanumeric() && !matches!(letter, '_' | '-' | '.' | '/' | '=')
    });

    &text[..end.unwrap_or(text.len())]
}

pub fn filled_template(template: &str, arguments: &[&str]) -> Result<String, String> {
    let mut filled = String::new();
    let mut places = 0;
    let mut letters = template.chars();

    while let Some(letter) = letters.next() {
        if letter != '%' {
            filled.push(letter);
            continue;
        }

        let verb = letters
            .next()
            .ok_or("the template ends with a single %, write %% for a percent sign")?;

        if verb == '%' {
            filled.push('%');
            continue;
        }

        if !matches!(verb, 's' | 'q' | 'l') {
            return Err(format!(
                "the template holds %{verb}, write %s for a text, %q for a text in double quotes, %l for a text in single quotes or %% for a percent sign"
            ));
        }

        let argument = arguments.get(places).copied().unwrap_or_default();
        places += 1;

        match verb {
            'q' => filled.push_str(&double_quoted(argument)?),
            'l' => filled.push_str(&single_quoted(argument)),
            _ => filled.push_str(argument),
        }
    }

    if places == arguments.len() {
        Ok(filled)
    } else {
        Err(format!(
            "the number of places in the template is {places} and the number of entries in fmtArguments is {}, write one entry for each place",
            arguments.len()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_in_single_quotes_expands_nothing_and_keeps_its_own_quotes() {
        for (text, quoted) in [
            ("git status", "'git status'"),
            ("echo $HOME", "'echo $HOME'"),
            ("echo 'it is' $(date)", r"'echo '\''it is'\'' $(date)'"),
            ("", "''"),
        ] {
            assert_eq!(single_quoted(text), quoted);
        }
    }

    #[test]
    fn a_text_in_double_quotes_keeps_every_letter_that_the_shell_would_change() {
        for (text, quoted) in [
            ("the \"blue\" build", r#""the \"blue\" build""#),
            (r"C:\work\new", r#""C:\\work\\new""#),
            (r"costs \$PRICE", r#""costs \\$PRICE""#),
            ("$HOME/bin", r#""$HOME/bin""#),
            ("left\tright", "\"left\tright\""),
            ("one\ntwo", "\"one\ntwo\""),
            ("10\u{a0}km", "\"10\u{a0}km\""),
            ("👩\u{200d}💻", "\"👩\u{200d}💻\""),
            ("`date \"+%F\"`", r#""`date \"+%F\"`""#),
            ("", r#""""#),
        ] {
            assert_eq!(double_quoted(text), Ok(quoted.to_string()));
        }
    }

    #[test]
    fn a_command_inside_double_quotes_stays_as_written() {
        for command in [
            r#"$(printf "%s" main)"#,
            r#"$(printf '%s)' "$(echo ")")")"#,
            "$(echo a # it's a ) comment\n)",
            r"$(echo \) \')",
            "$(case $1 in a) echo b ;; (c) echo d ;; esac)",
            "$(if true; then case x in x) echo \"y\" ;; esac; fi)",
            "$(echo case; echo \"y\")",
            "$((1 + (2 * 3)))",
            "$(echo ${#HOME} $#)",
        ] {
            let quoted = double_quoted(&format!("\"{command}\\"));

            assert_eq!(quoted, Ok(format!("\"\\\"{command}\\\\\"")));
        }
    }

    #[test]
    fn a_command_that_never_ends_is_refused() {
        for text in [
            "$(date",
            "$(echo 'a)",
            "$(echo \"a)",
            "$(echo # a)",
            "$(case x in x) echo",
            "$(echo \\",
        ] {
            assert_eq!(
                double_quoted(text),
                Err("the value opens $( and never closes it".to_string())
            );
        }
    }

    #[test]
    fn a_template_takes_each_argument_in_its_place() {
        for (template, arguments, filled) in [
            (
                "alias %s=%l",
                vec!["greet", "echo 'hi'"],
                r"alias greet='echo '\''hi'\'''",
            ),
            ("%s=%q\nexport %s", vec!["A", "b", "A"], "A=\"b\"\nexport A"),
            ("100%% %s", vec!["%s"], "100% %s"),
            ("plain", vec![], "plain"),
        ] {
            assert_eq!(
                filled_template(template, &arguments),
                Ok(filled.to_string())
            );
        }
    }

    #[test]
    fn a_template_with_a_wrong_verb_or_a_wrong_number_of_arguments_is_refused() {
        for (template, arguments, reason) in [
            ("%s=%d", vec!["a", "b"], "the template holds %d, write %s for a text, %q for a text in double quotes, %l for a text in single quotes or %% for a percent sign"),
            ("100%", vec![], "the template ends with a single %, write %% for a percent sign"),
            ("%s=%q", vec!["a"], "the number of places in the template is 2 and the number of entries in fmtArguments is 1, write one entry for each place"),
            ("%s", vec!["a", "b"], "the number of places in the template is 1 and the number of entries in fmtArguments is 2, write one entry for each place"),
            ("%q", vec!["$("], "the value opens $( and never closes it"),
        ] {
            assert_eq!(filled_template(template, &arguments), Err(reason.to_string()));
        }
    }
}
