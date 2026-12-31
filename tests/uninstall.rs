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

use std::path::Path;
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

#[test]
fn a_home_directory_after_setup_and_uninstall_contains_only_the_files_from_before() {
    let name = format!("uninstall-{}", std::process::id());
    let home = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::create_dir(&home).expect("the home directory of the test is new");

    let bash = |script: &str| {
        let output = Command::new("bash")
            .args(["--noprofile", "--norc", "-e", "-c", script])
            .env("HOME", &home)
            .env("PROGRAM", env!("CARGO_BIN_EXE_vib"))
            .current_dir(&home)
            .output()
            .expect("bash starts");
        let printed =
            String::from_utf8_lossy(&[output.stdout, output.stderr].concat()).into_owned();

        assert!(output.status.success(), "{script}: {printed}");

        printed
    };

    bash(SETUP);
    let files_before = bash("find . -type f ! -path ./.local/bin/vib -exec sha256sum {} + | sort");

    bash(".local/bin/vib setup --namespace=private --local-only --profile=laptop --force");
    assert_eq!(bash("grep -c vib .custom_shell"), "4\n");
    assert_eq!(
        bash("find .local/state/vib -type f | sort"),
        ".local/state/vib/lock\n.local/state/vib/shell.sh\n.local/state/vib/shell/private.sh\n.local/state/vib/written.json\n"
    );

    bash(".local/bin/vib uninstall --force");
    assert_eq!(
        bash("find . -type f -exec sha256sum {} + | sort"),
        files_before
    );
    assert_eq!(
        bash("ls .local/state .local/bin"),
        ".local/bin:\n\n.local/state:\n"
    );

    std::fs::remove_dir_all(&home).expect("the test removes its home directory");
}
