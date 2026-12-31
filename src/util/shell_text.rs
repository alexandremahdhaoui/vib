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

const BRACES_OF_A_COMMAND: [&str; 4] = ["${ ", "${\t", "${\n", "${|"];

#[derive(Clone, Copy, PartialEq)]
enum Open {
    Parenthesis,
    Brace,
    DoubleQuote,
}

pub fn single_quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

pub fn argument(text: &str) -> String {
    let is_plain = |letter: char| letter.is_ascii_alphanumeric() || "_./+-:@".contains(letter);

    if !text.is_empty() && text.chars().all(is_plain) {
        text.to_string()
    } else {
        single_quoted(text)
    }
}

pub fn double_quoted(text: &str) -> Result<String, String> {
    let mut quoted = String::from("\"");
    let mut rest = text;
    let mut braces = 0;
    let mut braces_before_the_backtick = None;

    while let Some(letter) = rest.chars().next() {
        let mut length = letter.len_utf8();

        match letter {
            '$' if rest.starts_with("$$") => length = 2,
            '$' if rest.starts_with("$[") => return Err(unsure("$[")),
            '$' if rest.starts_with("$(") => length = length_of_substitution(rest)?,
            '$' if rest.starts_with("${") => {
                refuse_a_command_in_braces(rest)?;
                braces += 1;
            }
            '}' if braces > 0 => braces -= 1,
            '\'' if braces > 0 => return Err(unsure("' inside ${ }")),
            '`' => match braces_before_the_backtick.take() {
                None => braces_before_the_backtick = Some(braces),
                Some(before) if before == braces => {}
                Some(_) => return Err(unclosed("${")),
            },
            '"' | '\\' => quoted.push('\\'),
            _ => {}
        }

        quoted.push_str(&rest[..length]);
        rest = &rest[length..];
    }

    if braces_before_the_backtick.is_some() {
        return Err(unclosed("`"));
    }

    if braces > 0 {
        return Err(unclosed("${"));
    }

    Ok(quoted + "\"")
}

pub fn open_function_body(body: &str) -> Option<String> {
    let trailing = body
        .chars()
        .rev()
        .take_while(|letter| *letter == '\\')
        .count();

    if trailing % 2 == 1 {
        return Some("the command cannot end with \\, bash would join the next line".to_string());
    }

    let command = format!("$({body}\n)");

    match length_of_substitution(&command) {
        Ok(length) if length < command.len() => Some("unexpected )".to_string()),
        Err(reason) if reason == unclosed("$(") => {
            Some("unclosed quote or parenthesis".to_string())
        }
        _ => None,
    }
}

fn length_of_substitution(text: &str) -> Result<usize, String> {
    let mut open = vec![Open::Parenthesis];
    let mut at = 2;

    while let Some(state) = open.last().copied() {
        let rest = &text[at..];
        let letter = rest.chars().next().ok_or_else(|| unclosed("$("))?;
        let behind = &rest[letter.len_utf8()..];
        let mut quotes = open
            .iter()
            .rev()
            .take_while(|part| **part != Open::Parenthesis);
        let in_quotes = quotes.any(|part| *part == Open::DoubleQuote);
        let mut length = letter.len_utf8();

        match letter {
            '\\' => length += behind.chars().next().map_or(0, char::len_utf8),
            '`' => return Err(unsure("a backtick inside $( )")),
            '"' if state == Open::DoubleQuote => {
                open.pop();
            }
            '"' => open.push(Open::DoubleQuote),
            '$' if behind.starts_with('$') => length = 2,
            '$' if behind.starts_with('[') => return Err(unsure("$[")),
            '$' if behind.starts_with('(') => {
                open.push(Open::Parenthesis);
                length = 2;
            }
            '$' if behind.starts_with('{') => {
                refuse_a_command_in_braces(rest)?;
                open.push(Open::Brace);
                length = 2;
            }
            '$' if behind.starts_with('\'') && !in_quotes => return Err(unsure("$' inside $( )")),
            '$' => length += first_word(behind).len(),
            '\'' if state == Open::Brace && in_quotes => return Err(unsure("' inside \"${ }\"")),
            '\'' if !in_quotes => length = 2 + behind.find('\'').ok_or_else(|| unclosed("$("))?,
            '}' if state == Open::Brace => {
                open.pop();
            }
            _ if state != Open::Parenthesis => {}
            '#' if text[..at].ends_with("\\\n") => return Err(unsure("# after \\ inside $( )")),
            '#' if text[..at].ends_with([' ', '\t', '\n', ';', '(', ')', '|', '&']) => {
                if text[..at].contains("$((") {
                    return Err(unsure("# inside $(( ))"));
                }

                length = rest.find('\n').ok_or_else(|| unclosed("$("))?;
            }
            '<' if rest.starts_with("<<<") => length = 3,
            '<' if behind.starts_with('<') => return Err(unsure("<< inside $( )")),
            '[' if !closes_the_subscript(behind) && text[..at].ends_with(is_part_of_a_word) => {
                return Err(unsure("an open [ inside $( )"));
            }
            '(' => open.push(Open::Parenthesis),
            ')' => {
                open.pop();
            }
            _ => match first_word(rest) {
                "" => {}
                "case" => return Err(unsure("case inside $( )")),
                word => length = word.len(),
            },
        }

        at += length;
    }

    Ok(at)
}

fn refuse_a_command_in_braces(text: &str) -> Result<(), String> {
    match BRACES_OF_A_COMMAND
        .iter()
        .find(|start| text.starts_with(**start))
    {
        Some(_) => Err(unsure("a command inside ${ }")),
        None => Ok(()),
    }
}

fn unclosed(start: &str) -> String {
    match start {
        "$(" => "missing closing ) for $(".to_string(),
        "${" => "missing closing } for ${".to_string(),
        _ => format!("missing closing {start}"),
    }
}

fn unsure(part: &str) -> String {
    format!("{part} is not supported, move the command into a function")
}

fn closes_the_subscript(text: &str) -> bool {
    text.split_once(']')
        .is_some_and(|(subscript, _)| !subscript.contains(['(', ')', '"', '\'', '\\']))
}

fn first_word(text: &str) -> &str {
    let end = text.find(|letter: char| !is_part_of_a_word(letter));

    &text[..end.unwrap_or(text.len())]
}

fn is_part_of_a_word(letter: char) -> bool {
    letter.is_alphanumeric() || matches!(letter, '_' | '-' | '.' | '/' | '=')
}

pub fn filled_template(template: &str, arguments: &[&str]) -> Result<String, String> {
    let mut filled = String::new();
    let mut placeholders = 0;
    let mut letters = template.chars();

    while let Some(letter) = letters.next() {
        if letter != '%' {
            filled.push(letter);
            continue;
        }

        let verb = letters
            .next()
            .ok_or("the template ends with a single %, use %% for a percent sign")?;

        if verb == '%' {
            filled.push('%');
            continue;
        }

        if !matches!(verb, 's' | 'q' | 'l') {
            return Err(format!(
                "unknown placeholder %{verb}, expected %s, %q, %l or %%"
            ));
        }

        let argument = arguments.get(placeholders).copied().unwrap_or_default();
        placeholders += 1;

        match verb {
            'q' => filled.push_str(&double_quoted(argument)?),
            'l' => filled.push_str(&single_quoted(argument)),
            _ => filled.push_str(argument),
        }
    }

    if placeholders == arguments.len() {
        Ok(filled)
    } else {
        Err(format!(
            "the template has {}, but fmtArguments has {}",
            counted(placeholders, "placeholder", "placeholders"),
            counted(arguments.len(), "entry", "entries")
        ))
    }
}

fn counted(number: usize, one: &str, many: &str) -> String {
    let word = if number == 1 { one } else { many };

    format!("{number} {word}")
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
    fn an_argument_gets_quotes_when_the_shell_would_change_it() {
        for (text, written) in [
            (
                "git@github.com:you/your-setup.git",
                "git@github.com:you/your-setup.git",
            ),
            ("/home/you/my server", "'/home/you/my server'"),
            ("a; rm file", "'a; rm file'"),
            ("", "''"),
        ] {
            assert_eq!(argument(text), written);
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
            "$(echo \"case\" $case; echo \"y\")",
            "$((1 + (2 * 3)))",
            "$(echo ${#HOME} $#)",
            "$(echo ${x%)*} \"b\")",
            "$(echo \"${x:-\")\"}\" \"b\")",
            "$(wc -l <<<\"a)\")",
        ] {
            let quoted = double_quoted(&format!("\"{command}\\"));

            assert_eq!(quoted, Ok(format!("\"\\\"{command}\\\\\"")));
        }
    }

    #[test]
    fn a_text_that_never_ends_is_refused() {
        for (text, start) in [
            ("$(date", "$("),
            ("$(echo 'a)", "$("),
            ("$(echo \"a)", "$("),
            ("$(echo # a)", "$("),
            ("$(echo \\", "$("),
            ("$(echo ${x)", "$("),
            ("it`s", "`"),
            ("${HOME", "${"),
            ("`echo ${x`}", "${"),
        ] {
            assert_eq!(double_quoted(text), Err(unclosed(start)), "{text}");
        }
    }

    #[test]
    fn a_text_whose_end_is_not_sure_is_refused_with_the_part_that_hides_the_end() {
        for (text, part) in [
            ("$(case x in x) echo b;; esac)", "case inside $( )"),
            ("$(cat <<E\n)\nE\n)", "<< inside $( )"),
            ("$(echo `echo b`)", "a backtick inside $( )"),
            (r"$(echo $'it\'s')", "$' inside $( )"),
            ("$(echo \"${x#'\"'}\")", "' inside \"${ }\""),
            ("$(echo a\\\n#b\n)", "# after \\ inside $( )"),
            ("$(echo ${ date; })", "a command inside ${ }"),
            ("${ date; }", "a command inside ${ }"),
            ("${x:-it's}", "' inside ${ }"),
            ("cost $[1", "$["),
            ("$(echo $[1)", "$["),
        ] {
            assert_eq!(double_quoted(text), Err(unsure(part)), "{text}");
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
            (
                "%s=%d",
                vec!["a", "b"],
                "unknown placeholder %d, expected %s, %q, %l or %%",
            ),
            (
                "100%",
                vec![],
                "the template ends with a single %, use %% for a percent sign",
            ),
            (
                "%s=%q",
                vec!["a"],
                "the template has 2 placeholders, but fmtArguments has 1 entry",
            ),
            (
                "%s",
                vec!["a", "b"],
                "the template has 1 placeholder, but fmtArguments has 2 entries",
            ),
            ("%q", vec!["$("], "missing closing ) for $("),
            ("%q", vec!["${"], "missing closing } for ${"),
            ("%q", vec!["`"], "missing closing `"),
        ] {
            assert_eq!(
                filled_template(template, &arguments),
                Err(reason.to_string())
            );
        }
    }
}
