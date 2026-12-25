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

#![allow(clippy::disallowed_methods, clippy::disallowed_types)]

use std::process::Command;

use vib::util::shell_text::{double_quoted, open_function_body};

const COPIED_COMMANDS: &[&str] = &[
    "echo a",
    "echo \"b\"",
    "echo 'c'",
    "echo \"a b\"  c",
    "echo ')'",
    "echo \")\"",
    r"echo \)",
    r#"echo \""#,
    r"echo \'",
    r"echo \\",
    r#"echo "\"""#,
    r#"echo "\\""#,
    r#"echo "\$x""#,
    "echo '\"'",
    "echo \"'\"",
    r"echo '\'",
    "echo \"it's\"",
    " (echo a)",
    " (echo a; (echo \"b\"))",
    "echo $(echo b)",
    "echo \"$(echo \"b\")\"",
    "echo \"$(echo \"$(echo \"c\")\")\"",
    "echo \"$(echo ')')\"",
    "echo $((1 + 2))",
    "echo $((1 + (2 * 3)))",
    "echo \"$(((1 + 2) * 3))\"",
    "echo a # b\n",
    "echo a # )\n",
    "echo a # it's\necho \"b\"\n",
    "echo a#b",
    "# )\necho \"b\"",
    "echo $#",
    "echo ${#y}",
    "echo ${x%)*} \"b\"",
    "echo ${y:-)} \"b\"",
    "echo \"${x:-\")\"}\" \"b\"",
    "echo \"${y:-\")\"}\" \"b\"",
    "echo \"${y:-)}\" \"b\"",
    "echo ${y:-\"a b\"}",
    "echo ${y:-'a b'}",
    "echo ${y:-$(echo \"b\")}",
    "echo ${y:-${x:-\"b\"}}",
    r"echo ${y:-\}} b",
    "echo \"${x/a/\"b\"}\"",
    "echo ${x//[()]/} \"b\"",
    "wc -l <<<\"a)\"",
    "cat <<<'a b'",
    "cat < /dev/null; echo \"b\"",
    "if true; then echo \"b\"; fi",
    "for i in a b; do echo \"$i\"; done",
    "while false; do :; done; echo \"b\"",
    "f() { echo \"$1\"; }; f \"a b\"",
    "{ echo \"b\"; }",
    "[[ a =~ (a|b) ]]&& echo \"b\"",
    "[ \"a\" = \"a\" ] && echo \"b\"",
    "z=(\"a b\" c); echo \"${z[0]}\"",
    "echo \"case\" \"in\" \"b\"",
    "echo a | tr \"a\" \"b\"",
    "echo a && echo \"b\" || echo \"c\"",
    "printf '%s\\n' \"a\" 'b)'",
    "\necho \"b\"\n",
];

const REFUSED_COMMANDS: &[&str] = &[
    "case a in a) echo \"b\";; esac",
    "case a in (a) echo \"b\";; esac",
    "case a in esac; echo \"b\"",
    "case a in a|b) echo b;; *) echo c;; esac",
    "if true; then case a in a) echo b;; esac; fi",
    "! case a in a) echo b;; esac",
    "coproc case a in a) :;; esac; echo \"b\"",
    "echo $(case a in a) echo b;; esac)",
    "for case in a; do echo \"$case\"; done",
    "echo case",
    "cat <<EOF\na) \"b\"\nEOF\n",
    "cat <<'EOF'\na) \"b\" \\c\nEOF\n",
    "cat <<EOF\nit's\nEOF\n",
    "cat <<EOF\ncase x in\nEOF\n",
    "cat <<-EOF\n\ta\n\tEOF\n",
    "echo $((1 << 2))",
    "echo `echo b`",
    "echo \"`echo \"a)\"`\" \"b\"",
    r"echo $'it\'s'",
    r"echo $'a\'b' c",
    "echo $'a'",
    "echo \"${x#'a'}\"",
    "echo a\\\n#b\n",
    "echo ${ echo b; }",
    "echo ${| REPLY=b; }",
    "z[$((0))]=a; echo \"b\"",
    "echo $((1 # 2\n))",
    "echo a[ b",
];

fn bash(arguments: &[&str], text: &str) -> (bool, String, String) {
    let output = Command::new("bash")
        .args(["--noprofile", "--norc"])
        .args(arguments)
        .args(["-c", text])
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .output()
        .expect("bash starts");

    (
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

fn value_in_bash(assignment: &str) -> String {
    let (_, value, mistakes) = bash(&[], &format!("x='a)b'\n{assignment}\nprintf '%s' \"$A\"\n"));

    assert_eq!(mistakes, "", "{assignment}");

    value
}

#[test]
fn each_copied_command_gives_the_value_that_bash_gives_without_vib() {
    let mut profile = String::new();

    for command in COPIED_COMMANDS {
        let quoted = double_quoted(&format!("<$({command})>")).expect(command);
        let by_vib = value_in_bash(&format!("A={quoted}"));
        let by_hand = value_in_bash(&format!("A=$({command})\nA=\"<$A>\""));

        assert_eq!(by_vib, by_hand, "{command}");

        profile.push_str(&format!("A={quoted}\n"));
    }

    let (accepted, _, mistakes) = bash(&["-n"], &profile);

    assert!(accepted && mistakes.is_empty(), "{mistakes}");
}

#[test]
fn a_parenthesis_behind_the_process_number_starts_no_command() {
    let quoted = double_quoted("$$(echo \")\")").expect("a text");

    assert!(value_in_bash(&format!("A={quoted}")).ends_with("(echo \")\")"));
}

#[test]
fn a_command_with_an_end_that_vib_cannot_find_is_refused_and_never_changed() {
    for command in REFUSED_COMMANDS {
        let refusal = double_quoted(&format!("$({command})")).expect_err(command);

        assert!(
            refusal.contains("move the command into a function"),
            "{command}: {refusal}"
        );
    }
}

#[test]
fn a_command_that_bash_accepts_works_inside_a_function() {
    for command in REFUSED_COMMANDS.iter().chain(COPIED_COMMANDS) {
        let function = format!("function f() {{\n{command}\n}}\n");
        let (accepted, _, mistakes) = bash(&["-n"], &function);

        if accepted && mistakes.is_empty() {
            assert_eq!(open_function_body(command), None, "{command}");
        }
    }
}
