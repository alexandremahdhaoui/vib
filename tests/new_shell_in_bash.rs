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
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

const SETUP: &str = r#"
mkdir -p .config/vib .local/share/vib/private/resources .local/share/vib/team/resources
cat > private.yaml <<'EOF'
defaultNamespace: private
repositories:
  - namespace: private
    profile: laptop
EOF
cat private.yaml - > both.yaml <<'EOF'
  - namespace: team
    profile: linux
EOF
cat > .local/share/vib/private/resources/laptop.yaml <<'EOF'
apiVersion: vib.amahdha.com/v1alpha1
kind: Profile
metadata:
  name: laptop
spec:
  push: false
  shellFile: .bashrc
  refs:
    - name: functions
EOF
cat > .local/share/vib/private/resources/functions.yaml <<'EOF'
apiVersion: vib.amahdha.com/v1alpha1
kind: ExpressionSet
metadata:
  name: functions
spec:
  resolverRef:
    name: function
    namespace: vib-system
  keyValues:
    - hello: echo hello
EOF
cat > .local/share/vib/team/resources/linux.yaml <<'EOF'
apiVersion: vib.amahdha.com/v1alpha1
kind: Profile
metadata:
  name: linux
spec:
  push: false
  refs:
    - name: aliases
---
apiVersion: vib.amahdha.com/v1alpha1
kind: ExpressionSet
metadata:
  name: aliases
spec:
  resolverRef:
    name: alias
    namespace: vib-system
  keyValues:
    - hello: echo "hello team"
EOF
cp both.yaml .config/vib/config.yaml
"#;

const FUNCTIONS: &str = ".local/share/vib/private/resources/functions.yaml";

const GENERATED: &str = "cd .local/state/vib && cat shell.sh shell/*.sh";

struct Home(PathBuf);

impl Home {
    fn new(name: &str) -> Self {
        let directory = format!("{name}-{}", std::process::id());
        let home = Path::new(env!("CARGO_TARGET_TMPDIR")).join(directory);
        std::fs::create_dir(&home).expect("the home directory of the test is new");

        let home = Self(home);
        home.run(SETUP);
        home.sync();

        home
    }

    fn command(&self, program: &str, arguments: &[&str]) -> Command {
        let mut command = Command::new(program);
        command
            .args(arguments)
            .current_dir(&self.0)
            .env_clear()
            .env("HOME", &self.0)
            .env("PATH", "/usr/bin:/bin")
            .env("VIB_CRONTAB_PROGRAM", "/missing/crontab")
            .stdin(Stdio::null());

        command
    }

    fn printed(&self, program: &str, arguments: &[&str]) -> (Option<i32>, String) {
        let output = self
            .command(program, arguments)
            .output()
            .expect("the program starts");
        let home = self.0.to_str().expect("the home directory is UTF-8");
        let printed = String::from_utf8_lossy(&[output.stdout, output.stderr].concat())
            .replace(home, "~")
            .lines()
            .filter(|line| !line.contains("terminal process group"))
            .filter(|line| !line.contains("no job control"))
            .map(|line| format!("{line}\n"))
            .collect();

        (output.status.code(), printed)
    }

    fn run(&self, script: &str) -> String {
        let (code, printed) = self.printed("bash", &["--noprofile", "--norc", "-ec", script]);
        assert_eq!(code, Some(0), "{script}: {printed}");

        printed
    }

    fn vib(&self, arguments: &[&str]) -> (Option<i32>, String) {
        self.printed(env!("CARGO_BIN_EXE_vib"), arguments)
    }

    fn sync(&self) {
        let (code, printed) = self.vib(&["sync", "--force"]);
        assert_eq!(code, Some(0), "{printed}");
    }

    fn new_shell(&self) -> String {
        self.printed(
            "setsid",
            &["--wait", "bash", "--noprofile", "-ic", "eval hello"],
        )
        .1
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).expect("the test removes its home directory");
    }
}

#[test]
fn a_new_shell_uses_the_last_repository_and_loads_changes_only_after_a_sync() {
    let home = Home::new("order");
    assert_eq!(home.new_shell(), "hello team\n");

    home.run("sed -i 's/hello team/good morning/' .local/share/vib/team/resources/linux.yaml");
    assert_eq!(home.new_shell(), "hello team\n");
    assert_eq!(
        home.vib(&["diff"]).1,
        "change managed ~/.local/state/vib/shell/team.sh
  - alias hello='echo \"hello team\"'
  + alias hello='echo \"good morning\"'
"
    );

    home.sync();
    assert_eq!(home.new_shell(), "good morning\n");
}

#[test]
fn a_repository_that_leaves_the_config_loses_its_file_and_its_line() {
    let home = Home::new("left-repository");
    home.run("cp private.yaml .config/vib/config.yaml; rm -r .local/share/vib/team");

    let (code, printed) = home.vib(&["sync", "--force"]);

    assert_eq!(code, Some(0), "{printed}");
    assert_eq!(home.new_shell(), "hello\n");
    assert_eq!(
        home.run(GENERATED),
        r#"# Managed by vib. Source: ~/.config/vib/config.yaml
{
  if [ -r "$HOME/.local/state/vib/shell/private.sh" ]; then
    . "$HOME/.local/state/vib/shell/private.sh"
  fi
}
# Managed by vib. Source: private/resources
function hello() {
echo hello
}
"#
    );
}

#[test]
fn a_broken_repository_stops_the_sync_and_with_force_only_its_shell_code_stays_as_it_was() {
    for (name, mistake, reason) in [
        ("broken-yaml", "later: [", "functions.yaml:"),
        (
            "broken-shell-code",
            "later: if true; then echo",
            "private/resources/functions.yaml: entry \"later\": line 2: syntax error",
        ),
        (
            "extglob-that-a-new-shell-does-not-know",
            "later: echo !(a)",
            "private/resources/functions.yaml: entry \"later\": line 1: syntax error",
        ),
    ] {
        let home = Home::new(name);
        let generated = home.run(GENERATED);
        home.run(&format!("echo '    - {mistake}' >> {FUNCTIONS}"));

        home.run("sed -i 's/hello team/good morning/' .local/share/vib/team/resources/linux.yaml");

        for (arguments, wanted) in [
            (&["sync"][..], generated.clone()),
            (
                &["sync", "--force"][..],
                generated.replace("hello team", "good morning"),
            ),
        ] {
            let (code, printed) = home.vib(arguments);

            assert_eq!(code, Some(1), "{name}: {printed}");
            assert!(printed.contains(reason), "{name}: {printed}");
            assert_eq!(home.run(GENERATED), wanted, "{name}: {arguments:?}");
        }

        assert_eq!(home.new_shell(), "good morning\n", "{name}");
    }
}

#[test]
fn sync_reads_all_entries_together_in_the_state_of_a_new_shell() {
    let home = Home::new("plain");
    let with_entries = |entries: &str| {
        home.run(&format!(
            "sed -e 's/name: functions/name: plain/' -e '/keyValues/,$d' {FUNCTIONS} > plain.yaml
sed -e 's/name: function$/name: plain/' plain.yaml > .local/share/vib/private/resources/plain.yaml
cat >> .local/share/vib/private/resources/plain.yaml <<'EOF'
  arbitraryKeys:
{entries}EOF"
        ));
        home.vib(&["sync", "--force"])
    };
    home.run(
        "sed -i 's/    - name: functions/    - name: plain\\n    - name: functions/' .local/share/vib/private/resources/laptop.yaml",
    );

    let (code, printed) = with_entries("    - echo a \\\n    - if true; then echo x; fi\n");
    assert_eq!(code, Some(1), "{printed}");
    assert!(
        printed.contains("error: invalid file private/resources: two entries do not work together, line 2: syntax error near unexpected token `then'. Run vib render --namespace=private to see this line\n"),
        "{printed}"
    );

    let (code, printed) = with_entries("    - export TOKEN=abc; if\n");
    assert_eq!(code, Some(1), "{printed}");
    assert!(
        printed.contains("plain.yaml: entry 1 of \"plain\": line 2: syntax error")
            && !printed.contains("abc"),
        "{printed}"
    );

    home.run(&format!(
        "echo '    - later: echo !(private|both).yaml' >> {FUNCTIONS}"
    ));
    let lint = || home.vib(&["lint", ".local/share/vib"]);
    let place = "private/resources/functions.yaml";
    let reason = "line 1: syntax error near unexpected token `('. A pattern such as !(a) works only after shopt -s extglob, add this command as a plain entry to an earlier set of the profile\n";
    let (code, printed) = with_entries("    - echo a\n");
    assert_eq!(code, Some(1), "{printed}");
    assert!(
        printed.contains(&format!(
            "error: invalid file {place}: entry \"later\": {reason}"
        )),
        "{printed}"
    );
    assert_eq!(
        lint(),
        (
            Some(1),
            format!("~/.local/share/vib/{place}:11:14: invalid shell code, {reason}")
        )
    );

    let (code, printed) = with_entries("    - shopt -s extglob\n");
    assert_eq!(code, Some(0), "{printed}");
    assert_eq!(home.new_shell(), "hello team\n");
    assert_eq!(lint(), (Some(0), String::new()));

    home.run(
        "sed -i -e '/name: plain/d' -e '$a\\    - name: plain' .local/share/vib/private/resources/laptop.yaml",
    );
    assert_eq!(home.vib(&["sync"]).0, Some(1));
    assert_eq!(lint().0, Some(1));
}

#[test]
fn an_alias_of_a_command_in_the_loader_keeps_the_aliases_of_later_repositories() {
    let home = Home::new("loader");
    home.run(&format!(
        "sed -i -e 's/name: function$/name: alias/' -e 's/hello: echo hello/.: echo a/' {FUNCTIONS}"
    ));

    home.sync();

    assert_eq!(home.new_shell(), "hello team\n");
}

#[test]
fn sync_refuses_an_alias_with_the_name_of_a_keyword_or_of_the_command_alias() {
    for name in ["if", "alias"] {
        let home = Home::new(&format!("alias-{name}"));
        let generated = home.run(GENERATED);
        home.run(&format!(
            "sed -i -e 's/name: function$/name: alias/' -e 's/hello: echo hello/{name}: echo a/' {FUNCTIONS}"
        ));

        let (code, printed) = home.vib(&["sync", "--force"]);

        assert_eq!(code, Some(1), "{printed}");
        assert!(
            printed.contains(&format!(
                "functions.yaml:10:7: cannot use the alias name \"{name}\""
            )),
            "{printed}"
        );
        assert_eq!(home.run(GENERATED), generated);
    }
}

#[test]
fn every_command_refuses_a_namespace_with_a_line_break() {
    let home = Home::new("namespace");
    let generated = home.run(GENERATED);
    home.run(
        "sed -i 's/namespace: team/namespace: \"team\\\\necho broken\"/' .config/vib/config.yaml
mv .local/share/vib/team $'.local/share/vib/team\\necho broken'",
    );

    let refuses = |command: &str| {
        let arguments: Vec<&str> = command.split(' ').collect();
        let (code, printed) = home.vib(&arguments);

        assert_eq!(code, Some(1), "{command}: {printed}");
        assert!(
            printed.contains(r#"invalid namespace "team\necho broken""#),
            "{command}: {printed}"
        );
    };

    for command in [
        "describe hello",
        "diff",
        "edit functions",
        "get all",
        "get all --all-namespaces",
        "grep hello",
        "render",
        "render profile laptop",
        "setup --profile=laptop",
        "sync --force",
    ] {
        refuses(command);
    }

    home.run(
        "sed -i /defaultNamespace/d .config/vib/config.yaml
sed -i /shellFile/d .local/share/vib/private/resources/laptop.yaml",
    );

    for command in [
        "diff",
        "get all --all-namespaces",
        "render",
        "sync --force",
        "sync --force --namespace=private",
    ] {
        refuses(command);
    }

    assert_eq!(home.run(GENERATED), generated);
}

#[test]
fn a_sync_that_wrote_only_some_files_leaves_a_shell_that_starts() {
    for (name, missing, printed) in [
        ("without-loader", "shell.sh", None),
        (
            "without-the-first",
            "shell/private.sh",
            Some("hello team\n"),
        ),
        ("without-the-last", "shell/team.sh", Some("hello\n")),
    ] {
        let home = Home::new(name);
        home.run(&format!("rm -f .local/state/vib/{missing}"));

        let shell = home.new_shell();

        match printed {
            Some(printed) => assert_eq!(shell, printed, "{name}"),
            None => assert!(!shell.contains("No such file"), "{name}: {shell}"),
        }

        home.sync();
        assert_eq!(home.new_shell(), "hello team\n", "{name}");
    }
}

#[test]
fn a_shell_starts_after_each_kill_of_a_sync() {
    let home = Home::new("killed");

    for (round, config) in (0..40).zip(["private.yaml", "both.yaml"].iter().cycle()) {
        home.run(&format!("cp {config} .config/vib/config.yaml"));

        let mut sync = home
            .command(env!("CARGO_BIN_EXE_vib"), &["sync", "--force"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("vib starts");
        sleep(Duration::from_millis(round * 3));
        sync.kill().expect("the test may stop vib");
        sync.wait().expect("vib ends");

        let shell = home.new_shell();
        assert!(
            ["hello\n", "hello team\n"].contains(&shell.as_str()),
            "{round}: {shell}"
        );
    }

    home.sync();
    assert_eq!(home.new_shell(), "hello team\n");
}
