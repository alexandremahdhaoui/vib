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

const FOREIGN: &str = "apiVersion: vib.amahdha.com/v1alpha1\nkind: Profile\nmetadata:\n  name: laptop\nspec:\n  push: false\n  refs:\n    - name: git\n      namespace: team\n";

const CONFIG: &str = "repositories:\n  - namespace: private\n    address: git@github.com:you/your-setup.git\n    profile: laptop\n";

fn set(name: &str, entries: &str) -> String {
    format!("---\napiVersion: vib.amahdha.com/v1alpha1\nkind: ExpressionSet\nmetadata:\n  name: {name}\nspec:\n  resolverRef:\n    name: alias\n    namespace: vib-system\n  keyValues:\n{entries}")
}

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
fn a_mistake_is_found_in_a_file_of_every_size() {
    let own_set = set("git", "    - g: git\n");
    let many_aliases = set(
        "many",
        &format!("    - a: &v echo\n{}", "    - b: *v\n".repeat(120)),
    );
    let many_entries = set("many", &"    - b: echo\n".repeat(100_000));
    let many_documents: String = (0..1100)
        .map(|number| set(&format!("many{number}"), "    - b: echo\n"))
        .collect();

    for (name, neighbor) in [
        ("aliases", many_aliases),
        ("entries", many_entries),
        ("documents", many_documents),
    ] {
        let home = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("large-{name}-{}", std::process::id()));
        let repository = home.join(".local/share/vib/private");
        let resources = repository.join("resources");

        std::fs::create_dir_all(&resources).expect("the home directory of the test is new");
        std::fs::write(
            resources.join("all.yaml"),
            format!("{FOREIGN}{own_set}{neighbor}"),
        )
        .expect("the test writes the resource file");

        let config = home.join(".config/vib");

        std::fs::create_dir_all(&config).expect("the directory of the config file is new");
        std::fs::write(config.join("config.yaml"), CONFIG).expect("the test writes the config");

        let lint = printed_by_vib(&home, &["lint", &repository.to_string_lossy()]);
        let render = printed_by_vib(&home, &["render"]);

        std::fs::remove_dir_all(&home).expect("the test removes its home directory");

        for (code, printed) in [lint, render] {
            assert_eq!(code, Some(1), "{name}: {printed}");
            assert!(
                printed.contains(
                    "all.yaml:9:18: cannot use namespace \"team\" here: remove \"namespace\" to use a resource of this repository"
                ),
                "{name}: {printed}"
            );
        }
    }
}
