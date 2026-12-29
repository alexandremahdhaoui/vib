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

const REPOSITORY: &str = r#"
mkdir -p .config/vib .local/share/vib code/setup/resources code/setup/scripts/common code/setup/files/tools/.config
ln -s ../../../code/setup .local/share/vib/private
cat > .config/vib/config.yaml <<'EOF'
defaultNamespace: private
repositories:
  - namespace: private
    address: git@github.com:you/your-setup.git
    profile: laptop
EOF
cat > code/setup/resources/profile.yaml <<'EOF'
apiVersion: vib.amahdha.com/v1alpha1
kind: Profile
metadata:
  name: laptop
spec:
  refs:
    - name: common
    - name: tools
EOF
cat > code/setup/resources/common.yaml <<'EOF'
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
cat > code/setup/resources/tools.yaml <<'EOF'
apiVersion: vib.amahdha.com/v1alpha1
kind: FileSet
metadata:
  name: tools
spec:
  comment: '#'
EOF
echo 'echo hello' > code/setup/scripts/common/morning
echo 'mouse on' > code/setup/files/tools/.config/conf
"#;

const INSTALLED: &str = "# Managed by vib. Source: private/scripts/common/morning
echo hello
# Managed by vib. Source: private/files/tools/.config/conf
mouse on
";

const SHOW_INSTALLED: &str = "cat .local/bin/morning .config/conf";

struct Home(PathBuf);

impl Home {
    fn with_installed_files(name: &str) -> Self {
        let directory = format!("{}-{}", name.replace(' ', "-"), std::process::id());
        let home = Path::new(env!("CARGO_TARGET_TMPDIR")).join(directory);
        std::fs::create_dir(&home).expect("the home directory of the test is new");

        let home = Self(home);
        home.bash(REPOSITORY);

        let (code, printed) = home.sync();
        assert_eq!(code, Some(0), "{printed}");
        assert_eq!(home.bash(SHOW_INSTALLED), INSTALLED);

        home
    }

    fn bash(&self, script: &str) -> String {
        let output = Command::new("bash")
            .args(["--noprofile", "--norc", "-e", "-c", script])
            .current_dir(&self.0)
            .output()
            .expect("bash starts");

        assert!(
            output.status.success(),
            "{script}: {}",
            String::from_utf8_lossy(&output.stderr)
        );

        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    fn sync(&self) -> (Option<i32>, String) {
        self.vib(&["sync", "--force"], "")
    }

    fn vib(&self, arguments: &[&str], namespace: &str) -> (Option<i32>, String) {
        let output = Command::new(env!("CARGO_BIN_EXE_vib"))
            .args(arguments)
            .env_clear()
            .env("HOME", &self.0)
            .env("VIB_NAMESPACE", namespace)
            .output()
            .expect("vib starts");
        let printed = [output.stdout, output.stderr].concat();
        let home = self.0.to_str().expect("the home directory is UTF-8");

        (
            output.status.code(),
            String::from_utf8_lossy(&printed).replace(home, "~"),
        )
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        self.bash("chmod -R u+rwX .");
        std::fs::remove_dir_all(&self.0).expect("the test removes its home directory");
    }
}

#[test]
fn sync_stops_and_every_installed_file_stays_when_the_repository_is_not_complete() {
    for (name, damage, reason) in [
        (
            "missing repository",
            "rm .local/share/vib/private",
            "private/resources does not exist",
        ),
        (
            "link that leads nowhere",
            "mv code/setup code/moved",
            "private/resources does not exist",
        ),
        (
            "empty repository",
            "rm -r code/setup; mkdir code/setup",
            "private/resources does not exist",
        ),
        (
            "empty resources",
            "rm code/setup/resources/*",
            "cannot find profile \"laptop\"",
        ),
        (
            "missing profile",
            "rm code/setup/resources/profile.yaml",
            "cannot find profile \"laptop\"",
        ),
        (
            "missing set",
            "rm code/setup/resources/tools.yaml",
            "cannot find set \"tools\"",
        ),
        (
            "invalid set",
            "echo 'kind: FileSet' > code/setup/resources/tools.yaml",
            "tools.yaml:1:1",
        ),
        (
            "set without its directory",
            "rm -r code/setup/files",
            "cannot find any file in private/files/tools",
        ),
        (
            "script set without its directory",
            "rm -r code/setup/scripts",
            "cannot find the script private/scripts/common/morning",
        ),
        (
            "file below an installed file",
            "mkdir -p code/setup/files/tools/.local/bin/morning; echo a > code/setup/files/tools/.local/bin/morning/file",
            "cannot install ~/.local/bin/morning/file, because private/resources/common.yaml installs a file at ~/.local/bin/morning",
        ),
        (
            "unreadable set",
            "chmod 0000 code/setup/files/tools",
            "Permission denied",
        ),
        (
            "unreadable resources",
            "chmod 0000 code/setup/resources",
            "Permission denied",
        ),
    ] {
        let home = Home::with_installed_files(name);
        home.bash(damage);

        let (code, printed) = home.sync();

        assert_eq!(code, Some(1), "{name}: {printed}");
        assert!(printed.contains(reason), "{name}: {printed}");
        assert_eq!(home.bash(SHOW_INSTALLED), INSTALLED, "{name}");
    }
}

#[test]
fn sync_and_diff_change_only_the_repository_of_the_variable_vib_namespace() {
    const TEAM: &str = r#"
mkdir -p .local/share/vib/team-a/resources .local/share/vib/team-a/files/editor
cat >> .config/vib/config.yaml <<'EOF'
  - namespace: team-a
    address: git@github.com:team/setup.git
    profile: linux
EOF
cat > .local/share/vib/team-a/resources/all.yaml <<'EOF'
apiVersion: vib.amahdha.com/v1alpha1
kind: Profile
metadata:
  name: linux
spec:
  refs:
    - name: editor
---
apiVersion: vib.amahdha.com/v1alpha1
kind: FileSet
metadata:
  name: editor
spec:
  comment: none
EOF
echo 'set number' > .local/share/vib/team-a/files/editor/.vimrc
echo 'echo changed' > code/setup/scripts/common/morning
rm code/setup/files/tools/.config/conf
echo 'new' > code/setup/files/tools/new
"#;
    let home = Home::with_installed_files("variable VIB_NAMESPACE");
    home.bash(TEAM);
    let created = "sync only team-a\ncreate managed ~/.vimrc\n  + set number\n";

    let shown = home.vib(&["diff"], "team-a");
    assert_eq!(shown, (Some(0), created.to_string()));

    let done = home.vib(&["sync", "--force"], "team-a");
    assert_eq!(done, (Some(0), format!("{created}Done\n")));
    assert_eq!(home.bash("cat .vimrc"), "set number\n");
    assert_eq!(home.bash(SHOW_INSTALLED), INSTALLED);

    let by_the_flag = home.vib(&["diff", "--namespace=private"], "team-a").1;
    assert!(
        by_the_flag.starts_with("sync only private\n") && !by_the_flag.contains(".vimrc"),
        "{by_the_flag}"
    );
}

#[test]
fn describe_finds_an_installed_file_by_its_complete_path_only() {
    let home = Home::with_installed_files("describe by path");
    home.bash("mkdir -p project/.config project/.local/bin; echo a > project/.config/conf");
    let describe = |directory: &str, path: &str| {
        let program = env!("CARGO_BIN_EXE_vib");

        home.bash(&format!(
            "export HOME=$PWD; cd {directory}; '{program}' describe {path} 2>&1 || true"
        ))
    };

    for (directory, path) in [
        (".", "~/.config/conf"),
        (".", ".config/conf"),
        (".", "./.config//conf"),
        (".config", "./conf"),
        ("project", "../.config/conf"),
    ] {
        let printed = describe(directory, path);

        assert!(
            printed.contains("Installed    ~/.config/conf\n") && printed.contains("up to date"),
            "{directory} {path}: {printed}"
        );
    }

    for (directory, path) in [
        (".", "~/project/.config/conf"),
        ("project", ".config/conf"),
        ("project", "./.local/bin/morning"),
        (".", "/etc/skel/.config/conf"),
        (".", "/does/not/exist/.local/bin/morning"),
    ] {
        let printed = describe(directory, path);

        assert!(
            printed.starts_with("vib: no profile installs"),
            "{directory} {path}: {printed}"
        );
    }

    home.bash("chmod 0000 .config/conf");
    let printed = describe(".", "~/.config/conf");

    assert!(printed.contains("Permission denied"), "{printed}");

    home.bash("rm -f .config/conf; mkdir .config/conf");
    let printed = describe(".", "~/.config/conf");

    assert!(
        printed.contains("Source       private/files/tools/.config/conf\n")
            && printed.contains("/.config/conf is a directory"),
        "{printed}"
    );
}

#[test]
fn a_file_that_the_user_deleted_and_wrote_again_belongs_to_the_user() {
    let home = Home::with_installed_files("deleted and written again");
    home.bash("sed -i '/name: tools/d' code/setup/resources/profile.yaml; rm -f .config/conf");
    assert_eq!(home.sync(), (Some(0), "Nothing to do\n".to_string()));

    home.bash("echo 'my own file' > .config/conf");

    assert_eq!(home.sync(), (Some(0), "Nothing to do\n".to_string()));
    assert_eq!(home.bash("cat .config/conf"), "my own file\n");
}

#[test]
fn sync_writes_a_lost_record_again_when_no_file_changes() {
    let home = Home::with_installed_files("lost record");
    home.bash("rm -r .local/state/vib");
    assert_eq!(home.sync(), (Some(0), "Nothing to do\n".to_string()));

    home.bash("echo 'mouse off' > code/setup/files/tools/.config/conf");

    let (code, printed) = home.sync();
    assert_eq!(code, Some(0), "{printed}");
    assert!(home.bash("cat .config/conf").ends_with("mouse off\n"));
}

#[test]
fn an_edited_block_stays_complete_when_a_later_change_of_the_same_run_fails() {
    let home = Home::with_installed_files("edited block and a failed run");
    home.bash("echo '  shellFile: .bashrc' >> code/setup/resources/profile.yaml");
    let (code, printed) = home.sync();
    assert_eq!(code, Some(0), "{printed}");

    home.bash("sed -i 's/^fi$/export EDITOR=vim\\nfi/' .bashrc");
    let edited = home.bash("cat .bashrc");
    home.bash("echo 'mouse off' > code/setup/files/tools/.config/conf; chmod a-w .config");

    let (code, printed) = home.sync();
    assert_eq!(code, Some(1), "{printed}");
    assert!(
        printed.contains("gets lost: export EDITOR=vim"),
        "{printed}"
    );
    assert_eq!(home.bash("cat .bashrc"), edited);

    home.bash("chmod u+w .config");
    let (code, printed) = home.sync();
    assert_eq!(code, Some(0), "{printed}");
    assert!(!home.bash("cat .bashrc").contains("EDITOR"), "{printed}");
}

#[test]
fn a_file_that_became_a_directory_stops_sync_until_somebody_moves_the_file() {
    let home = Home::with_installed_files("file that became a directory");
    home.bash(
        "cd code/setup/files/tools/.config; rm conf; mkdir conf; echo 'mouse off' > conf/file",
    );

    let refused = home.sync();
    assert_eq!(refused.0, Some(1), "{}", refused.1);
    assert!(
        refused.1.contains("~/.config/conf is a file"),
        "{}",
        refused.1
    );
    assert_eq!(home.bash(SHOW_INSTALLED), INSTALLED);

    home.bash("rm -f .config/conf");
    let done = home.sync();
    assert_eq!(done.0, Some(0), "{}", done.1);
    assert!(
        home.bash("cat .config/conf/file").ends_with("mouse off\n"),
        "{}",
        done.1
    );
}
