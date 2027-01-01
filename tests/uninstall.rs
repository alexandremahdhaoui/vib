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

const SETUP: &str = r#"
mkdir -p .local/bin .local/share/vib/private/resources .local/share/vib/private/files/tools
printf 'old line\n' > .custom_shell
cat > .local/share/vib/private/resources/all.yaml <<'EOF'
apiVersion: vib.amahdha.com/v1alpha1
kind: Profile
metadata:
  name: laptop
spec:
  push: false
  shellFile: .custom_shell
  refs:
    - name: tools
    - name: aliases
---
apiVersion: vib.amahdha.com/v1alpha1
kind: FileSet
metadata:
  name: tools
spec:
  comment: '#'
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
    - gs: git status
EOF
echo 'mouse on' > .local/share/vib/private/files/tools/.tmux.conf
cp "$PROGRAM" .local/bin/vib
"#;

const STOP_WHILE_THE_CONFIG_FILE_IS_MOVED_AWAY: &str = r#"
sum=$(sha256sum < .config/vib/config.yaml | cut -d ' ' -f 1)
mode=$(stat --format=%a .config/vib/config.yaml)
mv .config/vib/config.yaml .config/vib/.config.yaml.vib-1
printf '{"version":1,"run":"vib-1","directories":[],"keeps":[],"files":[{"place":{"root":"%s","name":".config/vib/config.yaml"},"old":"0%s %s","new":null}],"states":[]}' \
    "$HOME" "$mode" "$sum" > .local/state/vib/run.swap
"#;

struct Home {
    path: PathBuf,
    files_before: String,
}

impl Home {
    fn after_setup(name: &str) -> Self {
        let name = format!("uninstall-{name}-{}", std::process::id());
        let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        std::fs::create_dir(&path).expect("the home directory of the test is new");
        let mut home = Self {
            path,
            files_before: String::new(),
        };

        home.bash(SETUP);
        home.files_before =
            home.bash("find . -type f ! -path ./.local/bin/vib -exec sha256sum {} + | sort");
        home.bash(".local/bin/vib setup --namespace=private --local-only --profile=laptop --force");

        home
    }

    fn bash(&self, script: &str) -> String {
        let output = Command::new("bash")
            .args(["--noprofile", "--norc", "-e", "-c", script])
            .env("HOME", &self.path)
            .env("PROGRAM", env!("CARGO_BIN_EXE_vib"))
            .env("VIB_CRONTAB_PROGRAM", "/missing/crontab")
            .current_dir(&self.path)
            .output()
            .expect("bash starts");
        let printed =
            String::from_utf8_lossy(&[output.stdout, output.stderr].concat()).into_owned();

        assert!(output.status.success(), "{script}: {printed}");

        printed
    }

    fn contains_only_the_files_from_before(self) {
        assert_eq!(
            self.bash("find . -type f -exec sha256sum {} + | sort"),
            self.files_before
        );
        assert_eq!(
            self.bash("ls .local/state .local/bin"),
            ".local/bin:\n\n.local/state:\n"
        );

        std::fs::remove_dir_all(&self.path).expect("the test removes its home directory");
    }
}

#[test]
fn a_home_directory_after_setup_and_uninstall_contains_only_the_files_from_before() {
    let home = Home::after_setup("complete");

    assert_eq!(home.bash("grep -c vib .custom_shell"), "4\n");
    assert_eq!(
        home.bash("find .local/state/vib -type f | sort"),
        ".local/state/vib/lock\n.local/state/vib/shell.sh\n.local/state/vib/shell/private.sh\n.local/state/vib/written.json\n"
    );

    home.bash(".local/bin/vib uninstall --force");
    home.contains_only_the_files_from_before();
}

#[test]
fn an_uninstall_repairs_a_stopped_run_before_it_reads_the_config_file() {
    let home = Home::after_setup("stopped");

    home.bash(STOP_WHILE_THE_CONFIG_FILE_IS_MOVED_AWAY);

    let printed = home.bash(".local/bin/vib uninstall --force");
    let repair =
        "The last command stopped before its end. Undone changes: 1. Completed changes: 0.";

    assert_eq!(printed.matches(repair).count(), 1, "{printed}");
    home.contains_only_the_files_from_before();
}
