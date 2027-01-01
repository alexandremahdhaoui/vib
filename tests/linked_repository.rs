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

const CONFIG: &str = "defaultNamespace: private
repositories:
  - namespace: private
    address: git@github.com:you/your-setup.git
    profile: laptop
";

const RESOURCES: &str = "apiVersion: vib.amahdha.com/v1alpha1
kind: Profile
metadata:
  name: laptop
spec:
  push: false
  refs:
    - name: git
---
apiVersion: vib.amahdha.com/v1alpha1
kind: ExpressionSet
metadata:
  name: git
spec:
  resolverRef:
    name: alias
    namespace: vib-system
  keyValues:
    - gs: git status
";

fn printed_by_vib(home: &Path, arguments: &[&str]) -> (Option<i32>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_vib"))
        .args(arguments)
        .env_clear()
        .env("HOME", home)
        .env("VIB_CRONTAB_PROGRAM", "/missing/crontab")
        .output()
        .expect("vib starts");
    let printed = [output.stdout, output.stderr].concat();

    (
        output.status.code(),
        String::from_utf8_lossy(&printed).into_owned(),
    )
}

#[test]
fn a_symlink_to_a_working_directory_serves_as_the_directory_of_a_repository() {
    let home =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("linked-{}", std::process::id()));
    let working_directory = home.join("code/your-setup");
    let resources = working_directory.join("resources");
    let config = home.join(".config/vib");
    let data = home.join(".local/share/vib");

    for directory in [&resources, &config, &data] {
        std::fs::create_dir_all(directory).expect("the home directory of the test is new");
    }

    std::fs::write(resources.join("all.yaml"), RESOURCES).expect("the test writes the resources");
    std::fs::write(config.join("config.yaml"), CONFIG).expect("the test writes the config");
    std::os::unix::fs::symlink(&working_directory, data.join("private"))
        .expect("the test links the repository");

    let render = printed_by_vib(&home, &["render"]);
    let grep = printed_by_vib(&home, &["grep", "git status"]);

    std::fs::remove_dir_all(&home).expect("the test removes its home directory");

    assert_eq!(render, (Some(0), "alias gs='git status'\n".to_string()));
    assert_eq!(grep.0, Some(0), "{}", grep.1);
    assert!(
        grep.1.contains("all.yaml") && grep.1.contains("gs: git status"),
        "{}",
        grep.1
    );
}
