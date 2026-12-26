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

const SKILL: &str = include_str!("../skills/vib/SKILL.md");

const REPOSITORY: &str = r#"
mkdir -p .config/vib .local/share/vib/private/resources .local/share/vib/private/scripts/common
cat > .config/vib/config.yaml <<'EOF'
defaultNamespace: private
repositories:
  - namespace: private
    address: git@github.com:you/your-setup.git
    profile: laptop
  - namespace: team
    address: git@github.com:team/setup.git
    profile: laptop
EOF
cat > .local/share/vib/private/resources/laptop.yaml <<'EOF'
apiVersion: vib.amahdha.com/v1alpha1
kind: Profile
metadata:
  name: laptop
spec:
  refs:
    - name: common
---
apiVersion: vib.amahdha.com/v1alpha1
kind: ScriptSet
metadata:
  name: common
spec:
  comment: '#'
  scripts:
    - name: morning
      description: Say hello
EOF
echo 'echo hello' > .local/share/vib/private/scripts/common/morning
cp -R .local/share/vib/private .local/share/vib/team
cd .local/share/vib/team
mv scripts/common/morning scripts/common/evening
sed -i 's/morning/evening/; s/Say hello/Say good night/' resources/laptop.yaml
"#;

struct Home(PathBuf);

impl Home {
    fn new() -> Self {
        let directory = format!("claude-skill-{}", std::process::id());
        let home = Path::new(env!("CARGO_TARGET_TMPDIR")).join(directory);
        std::fs::create_dir(&home).expect("the home directory of the test is new");

        Self(home)
    }

    fn bash(&self, script: &str) -> String {
        let program = Path::new(env!("CARGO_BIN_EXE_vib"));
        let directory = program.parent().expect("the program has a directory");
        let output = Command::new("bash")
            .args([
                "--noprofile",
                "--norc",
                "-e",
                "-o",
                "pipefail",
                "-c",
                script,
            ])
            .current_dir(&self.0)
            .env_clear()
            .env("HOME", &self.0)
            .env("PATH", format!("{}:/usr/bin:/bin", directory.display()))
            .output()
            .expect("bash starts");
        let mistakes = String::from_utf8_lossy(&output.stderr);

        assert!(output.status.success(), "{script}: {mistakes}");

        String::from_utf8_lossy(&output.stdout).into_owned()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).expect("the test removes its home directory");
    }
}

#[test]
fn every_command_of_the_skill_runs() {
    let home = Home::new();
    home.bash(REPOSITORY);

    let commands: Vec<&str> = SKILL
        .split('`')
        .skip(1)
        .step_by(2)
        .filter(|code| code.starts_with("vib "))
        .collect();

    for start in ["get", "grep", "describe", "lint", "diff", "sync"] {
        let start = format!("vib {start}");

        assert!(
            commands.iter().any(|command| command.starts_with(&start)),
            "the skill does not contain {start}"
        );
    }

    for name in ["get", "grep"] {
        assert!(
            commands.iter().any(|command| {
                command.starts_with(&format!("vib {name}"))
                    && command.ends_with("--namespace=NAMESPACE")
            }),
            "the skill does not search each repository with vib {name}"
        );
    }

    for command in commands {
        let script = command
            .replace("=NAMESPACE", "=team")
            .replace("NAME", "morning")
            .replace("PATTERN", "hello");
        let printed = home.bash(&format!("yes | {{ {script}; }} || test $? = 141"));
        let is_for_the_team = command.ends_with("--namespace=NAMESPACE");
        let expected = match (command.split(' ').nth(1), is_for_the_team) {
            (Some("get"), false) => "\"description\": \"Say hello\"",
            (Some("get"), true) => "\"description\": \"Say good night\"",
            (Some("grep"), false) => "private/scripts/common/morning:1:echo hello",
            (Some("grep"), true) => "team/scripts/common/evening:1:echo hello",
            (Some("describe"), _) => "private/scripts/common/morning",
            _ => "",
        };

        assert!(printed.contains(expected), "{script}: {printed}");
    }

    assert_eq!(
        home.bash("sh .local/bin/morning"),
        "hello\n",
        "vib sync of the skill installs the script"
    );
}

#[test]
fn the_skill_stays_short() {
    assert!(SKILL.lines().count() <= 25);
}
