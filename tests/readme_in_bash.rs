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

use std::path::{Path, PathBuf};
use std::process::Command;

struct Example {
    script: String,
    output: String,
}

struct Home(PathBuf);

impl Home {
    fn new() -> Self {
        let home =
            Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("home-{}", std::process::id()));
        std::fs::create_dir(&home).expect("the home directory of the test is new");

        let copied = Command::new("cp")
            .arg("-R")
            .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("examples"))
            .arg(&home)
            .status()
            .expect("cp starts");
        assert!(copied.success(), "the test copies the examples");

        let created = Command::new("git")
            .args(["init", "--quiet", "--bare", "--initial-branch=main"])
            .arg(home.join("server/you/your-setup.git"))
            .status()
            .expect("git starts");
        assert!(created.success(), "the test creates the remote repository");

        std::fs::create_dir(home.join(".ssh")).expect("the home directory is empty");
        let created = Command::new("ssh-keygen")
            .args(["-q", "-t", "ed25519", "-N", "", "-f"])
            .arg(home.join(".ssh/id_ed25519"))
            .status()
            .expect("ssh-keygen starts");
        assert!(created.success(), "the test creates an SSH key");

        std::fs::write(
            home.join(".gitconfig"),
            format!(
                "[user]\n\tname = you\n\temail = you@example.com\n[ssh]\n\tvariant = simple\n[core]\n\tsshCommand = \"sh -c 'cd {} && eval \\\"$2\\\"' ssh\"\n",
                home.join("server").display()
            ),
        )
        .expect("the test writes the config file of git");

        Self(home)
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).expect("the test removes its home directory");
    }
}

fn blocks(document: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut lines = document.lines();

    while let Some(line) = lines.next() {
        let Some(language) = line.strip_prefix("```") else {
            assert!(
                !line.contains("```") && !line.contains("~~~"),
                "the README starts a block in a form that no test reads:\n{line}"
            );

            continue;
        };

        let body: Vec<&str> = lines.by_ref().take_while(|line| *line != "```").collect();
        found.push((language.to_string(), body.join("\n") + "\n"));
    }

    found
}

fn examples(document: &str) -> Vec<Example> {
    let mut examples: Vec<Example> = Vec::new();

    for (language, text) in blocks(document) {
        match (language.as_str(), examples.last_mut()) {
            ("sh", _) => examples.push(Example {
                script: text,
                output: String::new(),
            }),
            ("text", Some(example)) if example.output.is_empty() => example.output = text,
            _ => panic!("the README holds a block that no test runs or compares:\n{text}"),
        }
    }

    examples
}

fn with_placeholders(printed: &str) -> String {
    let start = "The newest commit in the clone is ";
    let Some((before, line)) = printed.split_once(start) else {
        return printed.to_string();
    };
    let (commit, after) = line.split_once('\n').expect("the line ends");
    let words: Vec<&str> = commit.split(' ').collect();

    assert!(
        matches!(words[..], [hash, "from", date, "with", "the", "key", key]
            if hash.len() == 40 && date.len() == 10 && key.starts_with("SHA256:")),
        "{commit}"
    );

    format!("{before}{start}HASH from DATE with the key KEY\n{after}")
}

#[test]
fn every_command_of_the_readme_runs_and_prints_the_shown_output() {
    let home = Home::new();
    let program = Path::new(env!("CARGO_BIN_EXE_vib"));
    let directory = program.parent().expect("the program has a directory");
    let examples = examples(include_str!("../README.md"));

    assert!(!examples.is_empty(), "the README shows no command");

    for example in examples {
        let output = Command::new("bash")
            .args([
                "--noprofile",
                "--norc",
                "-e",
                "-o",
                "pipefail",
                "-c",
                &example.script,
            ])
            .current_dir(&home.0)
            .env_clear()
            .env("HOME", &home.0)
            .env("VIB_CRONTAB_PROGRAM", "/missing/crontab")
            .env("PATH", format!("{}:/usr/bin:/bin", directory.display()))
            .output()
            .expect("bash starts");

        let mistakes = String::from_utf8_lossy(&output.stderr);

        assert!(output.status.success(), "{}{mistakes}", example.script);
        assert_eq!(mistakes, "", "{}", example.script);

        let printed = String::from_utf8_lossy(&output.stdout);
        let home_directory = home.0.to_str().expect("the home directory is UTF-8");

        assert_eq!(
            with_placeholders(&printed.replace(home_directory, "/home/you")),
            example.output,
            "{}",
            example.script
        );
    }
}
