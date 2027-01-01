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

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const TWO_MACHINES: &str = r#"
git init --quiet --bare --initial-branch=main remote.git
for machine in one two; do
  mkdir -p $machine/.config/vib $machine/.local/share/vib
  git config --file $machine/.gitconfig user.name "$machine"
  git config --file $machine/.gitconfig user.email "$machine@example.org"
  cat > $machine/.config/vib/config.yaml <<EOF
defaultNamespace: private
insecureSkipSignatureVerify: true
repositories:
  - namespace: private
    address: $PWD/remote.git
    profile: laptop
EOF
done
mkdir -p seed/resources seed/scripts/common
cat > seed/resources/all.yaml <<'EOF'
apiVersion: vib.amahdha.com/v1alpha1
kind: Profile
metadata:
  name: laptop
spec:
  push: true
  refs:
    - name: common
---
apiVersion: vib.amahdha.com/v1alpha1
kind: ScriptSet
metadata:
  name: common
spec:
  comment: none
  scripts:
    - name: morning
      description: Say hello
    - name: evening
      description: Say goodbye
EOF
echo 'echo hello' > seed/scripts/common/morning
echo 'echo goodbye' > seed/scripts/common/evening
git -C seed init --quiet --initial-branch=main
git -C seed add --all
git -C seed -c user.name=seed -c user.email=seed@example.org commit --quiet --message=seed
git -C seed push --quiet ../remote.git main
for machine in one two; do
  git clone --quiet remote.git $machine/.local/share/vib/private
done
"#;

const SECOND_REPOSITORY: &str = r#"
cp -R seed team
sed -i 's/laptop/team/; s/common/team/; s/morning/noon/; s/evening/night/' team/resources/all.yaml
mv team/scripts/common team/scripts/team
mv team/scripts/team/morning team/scripts/team/noon
mv team/scripts/team/evening team/scripts/team/night
git -C team add --all
git -C team -c user.name=seed -c user.email=seed@example.org commit --quiet --message=team
git clone --quiet --bare team team.git
for machine in one two; do
  git clone --quiet team.git $machine/.local/share/vib/team
  cat >> $machine/.config/vib/config.yaml <<EOF
  - namespace: team
    address: $PWD/team.git
    profile: team
EOF
done
"#;

const NOON: &str = ".local/share/vib/team/scripts/team/noon";

const REPOSITORY: &str = ".local/share/vib/private";

const TOKEN: &str = "token=ghp_$(printf %s invented | sha256sum | cut -c1-36)\n";

const MORNING: &str = ".local/share/vib/private/scripts/common/morning";

const EVENING: &str = ".local/share/vib/private/scripts/common/evening";

struct Machines(PathBuf);

impl Machines {
    fn new(name: &str) -> Self {
        let directory = format!("{}-{}", name.replace(' ', "-"), std::process::id());
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(directory);
        std::fs::create_dir(&root).expect("the directory of the test is new");

        let machines = Self(root);
        machines.bash(TWO_MACHINES);

        machines
    }

    fn bash(&self, script: &str) -> String {
        let output = Command::new("bash")
            .args(["--noprofile", "--norc", "-e", "-c", script])
            .env("HOME", &self.0)
            .env("GIT_CONFIG_NOSYSTEM", "1")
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

    fn command(&self, machine: &str, arguments: &[&str]) -> Command {
        let path = std::env::var_os("PATH").expect("PATH is set");
        let mut command = Command::new(env!("CARGO_BIN_EXE_vib"));
        command
            .args(arguments)
            .env_clear()
            .env("PATH", path)
            .env("HOME", self.0.join(machine))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("VIB_CRONTAB_PROGRAM", "/missing/crontab");

        command
    }

    fn vib(&self, machine: &str, arguments: &[&str]) -> (Option<i32>, String) {
        let output = self
            .command(machine, arguments)
            .output()
            .expect("vib starts");

        self.printed(&[], &output)
    }

    fn printed(&self, before: &[u8], output: &Output) -> (Option<i32>, String) {
        let printed = [before, &output.stdout, &output.stderr].concat();
        let root = self.0.to_str().expect("the directory is UTF-8");

        (
            output.status.code(),
            String::from_utf8_lossy(&printed).replace(root, "ROOT"),
        )
    }

    fn answered_after(&self, machine: &str, script: &str) -> (Option<i32>, String) {
        let mut child = self
            .command(machine, &["sync"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("vib starts");
        let mut list = Vec::new();

        while !list.ends_with(b"[y/N] ") {
            let mut byte = [0];
            let stdout = child.stdout.as_mut().expect("stdout is a pipe");
            stdout
                .read_exact(&mut byte)
                .expect("vib asks before it ends");
            list.extend(byte);
        }

        self.bash(script);
        let mut stdin = child.stdin.take().expect("stdin is a pipe");
        stdin.write_all(b"y\n").expect("vib reads the answer");
        drop(stdin);
        let output = child.wait_with_output().expect("vib ends");

        self.printed(&list, &output)
    }

    fn sync(&self, machine: &str) -> (Option<i32>, String) {
        self.vib(machine, &["sync", "--force"])
    }

    fn synced(&self, machine: &str) -> String {
        let (code, printed) = self.sync(machine);

        assert_eq!(code, Some(0), "{printed}");

        printed
    }

    fn follow_the_advice(&self, machine: &str, printed: &str) {
        let root = self.0.to_str().expect("the directory is UTF-8");
        let commands: String = printed
            .lines()
            .filter_map(|line| line.strip_prefix("  "))
            .map(|command| format!("{}\n", command.replace("ROOT", root)))
            .collect();

        self.bash(&format!(
            "export HOME=$PWD/{machine} GIT_PAGER=cat; cd {machine}; {commands}"
        ));
    }

    fn history(&self, repository: &str) -> String {
        self.bash(&format!("git -C {repository} log --format=%s main"))
    }

    fn state(&self, machine: &str) -> String {
        self.bash(&format!(
            "cd {machine}; git -C {REPOSITORY} rev-parse HEAD; git -C {REPOSITORY} status --porcelain; git -C {REPOSITORY} ls-files --stage; cat .local/bin/*; git -C ../remote.git rev-parse main"
        ))
    }
}

impl Drop for Machines {
    fn drop(&mut self) {
        self.bash("chmod -R u+rwX .");
        std::fs::remove_dir_all(&self.0).expect("the test removes its directory");
    }
}

#[test]
fn an_edit_of_one_machine_arrives_on_the_other_machine() {
    let machines = Machines::new("edit arrives");
    machines.synced("one");
    machines.synced("two");
    machines.bash(&format!("echo 'echo changed' > one/{MORNING}"));

    let printed = machines.synced("one");

    for line in [
        "commit private/scripts/common/morning",
        "push 1 commit of private, branch main to ROOT/remote.git",
    ] {
        assert!(printed.lines().any(|other| other == line), "{printed}");
    }
    assert_eq!(machines.history("remote.git"), "Local changes\nseed\n");

    let printed = machines.synced("two");

    assert!(
        printed.contains("merge 1 commit into private, branch main\n"),
        "{printed}"
    );
    assert_eq!(
        machines.bash("cat two/.local/bin/morning"),
        "echo changed\n"
    );
    assert_eq!(
        machines.history(&format!("two/{REPOSITORY}")),
        "Local changes\nseed\n"
    );
    assert_eq!(machines.synced("two"), "Nothing to do\n");
}

#[test]
fn edits_of_two_machines_in_different_files_get_merged_and_pushed() {
    let machines = Machines::new("two edits");
    machines.synced("one");
    machines.synced("two");
    machines.bash(&format!(
        "echo 'echo one' > one/{MORNING}; echo 'echo two' > two/{EVENING}"
    ));

    machines.synced("one");
    machines.synced("two");
    machines.synced("one");

    for machine in ["one", "two"] {
        assert_eq!(
            machines.bash(&format!(
                "cat {machine}/.local/bin/morning {machine}/.local/bin/evening"
            )),
            "echo one\necho two\n"
        );
    }
    assert!(machines.history("remote.git").starts_with(&format!(
        "Merge branch 'main' of {}/remote\n",
        machines.0.display()
    )));
}

#[test]
fn a_run_that_stops_changes_no_file_no_branch_and_no_index() {
    let both_changed_one_line = format!("echo 'echo two' > two/{MORNING}");
    let other_history = "
rewritten=$(git -C seed -c user.name=seed -c user.email=seed@example.org commit-tree -m rewritten 'HEAD^{tree}')
git -C seed push --quiet --force ../remote.git $rewritten:refs/heads/main";
    let wrong_yaml_after_the_merge = format!(
        "
tail -n +10 seed/resources/all.yaml > one/{REPOSITORY}/resources/more.yaml
sed -i 's/name: common/name: more/' one/{REPOSITORY}/resources/more.yaml
cp one/{REPOSITORY}/resources/more.yaml two/{REPOSITORY}/resources/other.yaml
cp -R one/{REPOSITORY}/scripts/common one/{REPOSITORY}/scripts/more
cp -R two/{REPOSITORY}/scripts/common two/{REPOSITORY}/scripts/more
echo 'echo one' > two/{REPOSITORY}/scripts/more/morning
git -C one/{REPOSITORY} add --all
git -C one/{REPOSITORY} -c user.name=one -c user.email=one@example.org commit --quiet --message=more
git -C one/{REPOSITORY} push --quiet"
    );
    let removed_profile = "
git clone --quiet remote.git other
rm -r other/resources
git -C other -c user.name=other -c user.email=other@example.org commit --quiet --all --message=removed
git -C other push --quiet";
    let symbolic_link = "
git clone --quiet remote.git other
ln -s morning other/scripts/common/link
git -C other add --all
git -C other -c user.name=other -c user.email=other@example.org commit --quiet --message=link
git -C other push --quiet";
    let no_common_history = format!(
        "
mkdir another; cp -R seed/resources seed/scripts another
git -C another init --quiet --initial-branch=main
git -C another add --all
git -C another -c user.name=another -c user.email=another@example.org commit --quiet --message=another
rm -rf two/{REPOSITORY}
mv another two/{REPOSITORY}"
    );
    let ignored_file_in_the_way = format!(
        "
git clone --quiet remote.git other
echo theirs > other/local.conf
git -C other add --all
git -C other -c user.name=other -c user.email=other@example.org commit --quiet --message=local
git -C other push --quiet
echo local.conf > two/{REPOSITORY}/.git/info/exclude
echo mine > two/{REPOSITORY}/local.conf"
    );
    let unfinished_merge = format!(
        "
echo 'echo two' > two/{MORNING}
git -C two/{REPOSITORY} -c user.name=two -c user.email=two@example.org commit --quiet --all --message=two
git -C two/{REPOSITORY} fetch --quiet
HOME=$PWD/two git -C two/{REPOSITORY} merge origin/main > two/merge.log || true"
    );

    for (name, damage, reason) in [
        (
            "conflict",
            both_changed_one_line.as_str(),
            "the merge has a conflict in scripts/common/morning",
        ),
        (
            "wrong YAML after the merge",
            wrong_yaml_after_the_merge.as_str(),
            "private/resources/other.yaml: ",
        ),
        (
            "removed profile",
            removed_profile,
            "cannot find profile \"laptop\"",
        ),
        ("symbolic link", symbolic_link, "scripts/common/link"),
        (
            "no common history",
            no_common_history.as_str(),
            "no common history",
        ),
        (
            "rewritten history",
            other_history,
            "has a new history of branch main",
        ),
        (
            "unfinished merge",
            unfinished_merge.as_str(),
            "git merge is not finished in ",
        ),
        (
            "ignored file in the way",
            ignored_file_in_the_way.as_str(),
            "move your file to another place and start the command again",
        ),
    ] {
        let machines = Machines::new(name);
        machines.synced("two");
        machines.synced("one");
        machines.bash(&format!("echo 'echo one' > one/{MORNING}"));
        machines.synced("one");
        machines.bash(damage);
        let before = machines.state("two");

        let (code, printed) = machines.sync("two");

        assert_eq!(code, Some(1), "{name}: {printed}");
        assert!(printed.contains(reason), "{name}: {printed}");
        assert_eq!(machines.state("two"), before, "{name}");
    }
}

#[test]
fn a_commit_that_somebody_removed_from_the_server_never_comes_back() {
    let add_a_password = "
echo 'echo password' > seed/scripts/common/evening
git -C seed -c user.name=seed -c user.email=seed@example.org commit --quiet --all --message=password
git -C seed push --quiet ../remote.git main";
    let remove_the_password = "git -C seed push --quiet --force ../remote.git HEAD~1:main";
    let clone_again =
        format!("rm -rf one/{REPOSITORY}; git clone --quiet remote.git one/{REPOSITORY}");
    let pull_by_hand = format!("git -C one/{REPOSITORY} pull --quiet");

    for (name, takes_the_password) in [
        ("removed before the first sync", clone_again),
        ("removed after a pull by hand", pull_by_hand),
    ] {
        let machines = Machines::new(name);
        let is_synced_before = takes_the_password.contains("pull");

        if is_synced_before {
            machines.synced("one");
        }

        machines.bash(add_a_password);
        machines.bash(&takes_the_password);
        machines.bash(remove_the_password);

        let (code, printed) = machines.sync("one");

        assert_eq!(
            machines.history("remote.git"),
            "seed\n",
            "{name}: {printed}"
        );
        assert_eq!(code, Some(1), "{name}: {printed}");
        assert!(
            printed.contains("has a new history of branch main"),
            "{name}: {printed}"
        );
    }
}

#[test]
fn the_list_names_each_file_that_git_ignores_and_vib_does_not_install() {
    let machines = Machines::new("ignored file");
    machines.bash(&format!(
        "cd one/{REPOSITORY}
mkdir -p files/tools files/unused
echo a > files/tools/.known
echo b > files/tools/local.conf
echo c > files/unused/local.conf
echo d > files/unused/known
git update-index --force-remove scripts/common/evening
git -c user.name=one -c user.email=one@example.org commit --quiet --message=untracked
sed -i 's/    - name: common/&\\n    - name: tools/; s/    - name: evening/#&/; s/      description: Say goodbye/#&/' resources/all.yaml
cat > resources/tools.yaml <<'EOF'
apiVersion: vib.amahdha.com/v1alpha1
kind: FileSet
metadata:
  name: tools
spec:
  comment: none
---
apiVersion: vib.amahdha.com/v1alpha1
kind: FileSet
metadata:
  name: unused
spec:
  comment: none
EOF"
    ));
    let info = |source: &str, installed: &str| {
        format!("info: git ignores private/{source}, so vib does not install ~/{installed}\n")
    };
    let ignored = [
        info("scripts/common/.morning.swp", ".local/bin/.morning.swp"),
        info("scripts/common/evening", ".local/bin/evening"),
        info("files/tools/..known.swp", "..known.swp"),
        info("files/tools/local.conf", "local.conf"),
    ];
    let setup = ["setup", "--profile=laptop", "--force"];
    machines.bash(&format!(
        "cd one/{REPOSITORY}
echo unsaved > files/tools/..known.swp
echo unsaved > scripts/common/.morning.swp
printf '*.swp\\nlocal.conf\\nevening\\n' > .gitignore"
    ));

    for arguments in [&setup[..], &["diff"], &["sync", "--force"]] {
        let (code, printed) = machines.vib("one", arguments);

        assert_eq!(code, Some(0), "{arguments:?}: {printed}");

        for line in &ignored {
            assert_eq!(
                printed.matches(line).count(),
                1,
                "{arguments:?}: {line}{printed}"
            );
        }

        let (code, described) = machines.vib("one", &["describe", "morning"]);
        assert_eq!(code, Some(0), "{described}");
        assert!(!printed.contains("files/unused/local.conf"), "{printed}");
        assert_eq!(
            machines.bash("cd one; find . -type f ! -path './.local/s*' ! -path './.config/*' ! -name .gitconfig | sort"),
            "./.known\n./.local/bin/morning\n",
            "{arguments:?}"
        );
    }

    assert_eq!(
        machines.synced("one"),
        format!("{}Nothing to do\n", ignored.concat())
    );

    machines.bash(&format!(
        "echo '*.swp' > one/{REPOSITORY}/.gitignore
sed -i 's/^#//' one/{REPOSITORY}/resources/all.yaml"
    ));
    machines.synced("one");

    assert_eq!(
        machines.bash("cat one/local.conf one/.known one/.local/bin/evening"),
        "b\na\necho goodbye\n"
    );

    machines.bash(&format!(
        "cd one/{REPOSITORY}
git update-index --force-remove files/tools/local.conf scripts/common/evening scripts/common/morning
printf '*.swp\\nlocal.conf\\nevening\\n' > .gitignore"
    ));
    let before = machines.state("one");

    for arguments in [&["diff"][..], &["sync", "--force"]] {
        assert_eq!(
            machines.vib("one", arguments),
            (Some(1), "vib: Nothing changed: invalid file private/resources/all.yaml:20:13: cannot find the script private/scripts/common/evening, because git ignores it\\n".replace("\\n", "\n"))
        );
        assert_eq!(machines.state("one"), before);
    }

    machines.bash(&format!(
        "sed -i 's/    - name: evening/#&/; s/      description: Say goodbye/#&/' one/{REPOSITORY}/resources/all.yaml"
    ));
    let printed = machines.synced("one");

    assert!(!printed.contains("forget"), "{printed}");
    assert_eq!(
        machines.bash("git -C remote.git ls-tree -r --name-only main files/tools scripts"),
        "files/tools/.known\nscripts/common/morning\n"
    );

    for line in [
        &ignored[1],
        &ignored[3],
        "remove unused ROOT/one/local.conf\n",
        "remove unused ROOT/one/.local/bin/evening\n",
        "2 files will be removed\n",
    ] {
        assert!(printed.contains(line), "{line}{printed}");
    }

    assert_eq!(
        machines.bash(&format!(
            "cat one/{REPOSITORY}/files/tools/local.conf one/{EVENING}; ls -A one/.local/bin"
        )),
        "b\necho goodbye\nmorning\n"
    );

    machines.bash(&format!(
        "cd one/{REPOSITORY}
git update-index --force-remove files/tools/.known
echo files >> .gitignore"
    ));
    let (code, printed) = machines.sync("one");

    assert_eq!(code, Some(1), "{printed}");
    assert!(
        printed.contains("private/resources/tools.yaml:4:9: cannot find any file in private/files/tools, because git ignores it\n"),
        "{printed}"
    );

    machines.bash(&format!(
        "git -C one/{REPOSITORY} add --force files/tools/local.conf"
    ));
    let printed = machines.synced("one");

    assert!(
        printed.contains("remove unused ROOT/one/.known\n"),
        "{printed}"
    );
    assert!(!printed.contains(&ignored[3]), "{printed}");
    assert_eq!(machines.bash("cat one/local.conf"), "b\n");
}

#[test]
fn a_deleted_branch_of_the_server_is_not_called_a_rewritten_history() {
    let machines = Machines::new("deleted branch");
    machines.synced("one");
    machines.bash(&format!(
        "echo 'echo changed' > one/{MORNING}; git -C remote.git update-ref -d refs/heads/main"
    ));

    let (code, printed) = machines.sync("one");

    assert_eq!(code, Some(1), "{printed}");
    assert_eq!(
        printed,
        "vib: Nothing changed: cannot sync private, somebody deleted or renamed branch main on the server. Ask why before you push it again, because a push brings back every commit of this machine, also a removed password\n"
    );
    assert!(!machines.0.join("remote.git/refs/heads/main").exists());

    machines.bash(&format!(
        "git -C one/{REPOSITORY} push --quiet \"$PWD/remote.git\" main"
    ));
    machines.synced("one");

    assert_eq!(machines.history("remote.git"), "Local changes\nseed\n");
}

#[test]
fn the_advice_after_a_rewritten_history_keeps_every_own_commit_and_edit() {
    let machines = Machines::new("follow the advice");
    machines.bash(&format!(
        "sed -i 's/push: true/push: false/' seed/resources/all.yaml
git -C seed -c user.name=seed -c user.email=seed@example.org commit --quiet --all --message='push false'
git -C seed push --quiet ../remote.git main
git -C one/{REPOSITORY} pull --quiet"
    ));
    machines.synced("one");
    machines.bash(&format!("echo 'echo saved' > one/{MORNING}"));
    machines.synced("one");
    machines.bash(&format!(
        "echo 'echo unsaved' > one/{EVENING}
rewritten=$(git -C seed -c user.name=seed -c user.email=seed@example.org commit-tree -m rewritten 'HEAD^{{tree}}')
git -C seed push --quiet --force ../remote.git $rewritten:refs/heads/main"
    ));
    let rewritten = machines.bash("git -C remote.git rev-parse main");

    let (code, printed) = machines.sync("one");

    assert_eq!(code, Some(1), "{printed}");
    assert!(
        printed.contains("The number of commits that only this machine has is 1.")
            && printed.contains(rewritten.trim()),
        "{printed}"
    );

    machines.follow_the_advice("one", &printed);
    machines.synced("one");

    assert_eq!(
        machines.history(&format!("one/{REPOSITORY}-old")),
        "Local changes\npush false\nseed\n"
    );
    assert_eq!(
        machines.bash(&format!(
            "cat one/{REPOSITORY}-old/scripts/common/morning one/{REPOSITORY}-old/scripts/common/evening"
        )),
        "echo saved\necho unsaved\n"
    );
    assert_eq!(
        machines.history(&format!("one/{REPOSITORY}")),
        "rewritten\n"
    );
}

#[test]
fn a_server_that_was_created_again_gets_a_new_history() {
    let machines = Machines::new("server created again");
    machines.synced("one");
    machines.bash("rm -rf remote.git; git init --quiet --bare --initial-branch=main remote.git");

    let (code, printed) = machines.sync("one");
    assert_eq!(code, Some(1), "{printed}");
    assert!(printed.contains("somebody deleted or renamed"), "{printed}");

    machines.bash(&format!(
        "cd one/{REPOSITORY}
new=$(git -c user.name=one -c user.email=one@example.org commit-tree -m 'new history' 'HEAD^{{tree}}')
git update-ref refs/heads/main $new"
    ));
    machines.synced("one");

    assert_eq!(machines.history("remote.git"), "new history\n");
}

#[test]
fn a_new_address_with_an_empty_repository_gets_the_whole_history() {
    let machines = Machines::new("new address");
    machines.synced("one");
    machines.bash(&format!(
        "git init --quiet --bare --initial-branch=main new.git
sed -i 's/remote.git/new.git/' one/.config/vib/config.yaml
echo 'echo changed' > one/{MORNING}"
    ));

    machines.synced("one");

    assert_eq!(machines.history("new.git"), "Local changes\nseed\n");
    assert_eq!(machines.history("remote.git"), "seed\n");
}

#[test]
fn an_edit_while_the_question_waits_stays_for_the_next_run() {
    let machines = Machines::new("edit during the question");
    machines.synced("one");
    machines.bash(&format!("echo 'echo first' > one/{MORNING}"));

    let (code, printed) =
        machines.answered_after("one", &format!("echo 'echo later' > one/{MORNING}"));

    assert_eq!(code, Some(0), "{printed}");
    assert!(printed.contains("  + echo first\n"), "{printed}");
    assert_eq!(machines.bash("cat one/.local/bin/morning"), "echo first\n");
    assert_eq!(
        machines.bash("git -C remote.git show main:scripts/common/morning"),
        "echo first\n"
    );
    assert_eq!(machines.bash(&format!("cat one/{MORNING}")), "echo later\n");

    let printed = machines.synced("one");

    assert!(printed.contains("  + echo later\n"), "{printed}");
    assert_eq!(machines.bash("cat one/.local/bin/morning"), "echo later\n");
}

#[test]
fn a_server_that_loses_a_commit_while_the_question_waits_does_not_get_it_back() {
    let machines = Machines::new("server goes back");
    machines.synced("one");
    machines.synced("two");
    machines.bash(&format!("echo 'echo password' > one/{EVENING}"));
    machines.synced("one");
    machines.bash(&format!("echo 'echo two' > two/{MORNING}"));

    let (code, printed) = machines.answered_after(
        "two",
        "git -C seed push --quiet --force ../remote.git main:main",
    );

    assert_eq!(machines.history("remote.git"), "seed\n", "{printed}");
    assert_eq!(code, Some(1), "{printed}");
}

#[test]
fn two_namespaces_of_one_clone_are_refused_before_the_question() {
    let machines = Machines::new("one clone");
    machines.synced("one");
    machines.bash(&format!(
        "ln -s private one/.local/share/vib/team
cat >> one/.config/vib/config.yaml <<EOF
  - namespace: team
    address: $PWD/remote.git
    profile: empty
EOF
cat > one/{REPOSITORY}/resources/empty.yaml <<'EOF'
apiVersion: vib.amahdha.com/v1alpha1
kind: Profile
metadata:
  name: empty
spec:
  push: true
  refs: []
EOF"
    ));
    let before = machines.state("one");

    let (code, printed) = machines.sync("one");

    assert_eq!(code, Some(1), "{printed}");
    assert_eq!(machines.state("one"), before);
    assert_eq!(printed.lines().count(), 1, "{printed}");
    assert!(
        printed.contains("private") && printed.contains("team"),
        "{printed}"
    );
    assert!(!printed.contains("edited during the run"), "{printed}");
}

#[test]
fn a_secret_stops_every_run_that_would_commit_or_push_it() {
    let commit = |message: &str| {
        format!("git -C one/{REPOSITORY} -c user.name=one -c user.email=one@example.org commit --quiet --all --message={message}")
    };
    let add = format!("printf 'echo hello\\nexport TOKEN=%s\\n' $token > one/{MORNING}");
    let push_false =
        format!("sed -i 's/push: true/push: false/' one/{REPOSITORY}/resources/all.yaml");
    let repaired = format!(
        "{add}; {}; echo 'echo hello' > one/{MORNING}; {}",
        commit("token"),
        commit("repaired")
    );
    let empty_server = format!(
        "rm -rf remote.git one/{REPOSITORY}
git init --quiet --bare --initial-branch=main remote.git
cp -R seed one/{REPOSITORY}"
    );
    let in_changes = "Move the secret to a file outside of the repository. If it is no secret, add the comment betterleaks:allow to the line, or add the SHA-256 hash of the text to private/.betterleaksignore\n";
    let in_an_old_commit = "Take the secret out of this commit before you run vib sync again, because a push sends every commit\n";

    for (name, script, advice) in [
        ("secret in a new change", add.clone(), in_changes),
        (
            "secret without push",
            format!("{push_false}; {add}"),
            in_changes,
        ),
        (
            "secret without network",
            format!("{add}; mv remote.git away.git"),
            in_changes,
        ),
        (
            "secret in an old commit",
            repaired.clone(),
            in_an_old_commit,
        ),
        (
            "secret in a first push",
            format!("{empty_server}; {repaired}"),
            in_an_old_commit,
        ),
    ] {
        let machines = Machines::new(name);
        machines.bash(&format!("{TOKEN}{script}"));
        let token = machines.bash(&format!("{TOKEN}printf %s $token"));
        let state = format!("ls -A one; git -C one/{REPOSITORY} log --format=%H; git -C one/{REPOSITORY} status --porcelain; git -C one/{REPOSITORY} ls-files --stage; git -C remote.git log --format=%H main 2> /dev/null || true");
        let before = machines.bash(&state);

        for arguments in [&["diff"][..], &["sync", "--force"]] {
            let (code, printed) = machines.vib("one", arguments);

            assert!(
                !printed.contains(&token),
                "{name}: the output has the token"
            );
            assert_eq!(code, Some(1), "{name}: {printed}");
            assert!(
                printed.contains("private/scripts/common/morning:2 in commit ")
                    && printed.contains(" by the rule github-pat"),
                "{name}: {printed}"
            );
            assert!(printed.ends_with(advice), "{name}: {printed}");
            assert_eq!(machines.bash(&state), before, "{name}");
        }
    }
}

#[test]
fn a_secret_outside_of_the_content_of_a_file_stops_the_push_and_stays_hidden() {
    let commit = |arguments: &str| {
        format!("cd one/{REPOSITORY}; git config user.name one; git config user.email one@example.org; {arguments}")
    };

    for (name, script, expected) in [
        (
            "secret in a message",
            commit("git commit --quiet --allow-empty --message=\"use $token\""),
            "cannot push private, betterleaks found a possible secret in the message in commit ",
        ),
        (
            "secret in the author",
            commit("git -c user.name=$token commit --quiet --allow-empty --message=one"),
            "cannot push private, betterleaks found a possible secret in the author in commit ",
        ),
        (
            "secret in a file name",
            format!("echo x > \"one/{REPOSITORY}/k $token\""),
            "cannot commit private, betterleaks found a possible secret in the file name private/k *** in commit ",
        ),
        (
            "secret in the name of a binary file",
            format!("printf 'a\\0b' > one/{REPOSITORY}/$token"),
            "cannot commit private, betterleaks found a possible secret in the file name private/*** in commit ",
        ),
        (
            "secret in the branch",
            commit("git branch --quiet --move $token"),
            "cannot push private, betterleaks found a possible secret in the name of its branch by the rule github-pat. Rename the branch in ~/.local/share/vib/private with git branch -m NEW_NAME\n",
        ),
        (
            "secret in a wrong resource",
            format!("echo \"kind: $token\" > one/{REPOSITORY}/resources/all.yaml"),
            "cannot commit private, betterleaks found a possible secret in private/resources/all.yaml:1 in commit ",
        ),
        (
            "secret in the newest commit",
            commit("echo $token > key; git add key; git commit --quiet --message=one"),
            "cannot push private, betterleaks found a possible secret in private/key:1 in commit ",
        ),
        (
            "private key in two commits",
            commit("begin='-----BEGIN RSA PRIVATE KEY-----'
echo \"$begin\" > key
git add key
git commit --quiet --message=one
{ echo \"$begin\"; for i in 1 2 3 4; do printf %s $i | sha256sum | cut -c1-64; done; echo '-----END RSA PRIVATE KEY-----'; } > key"),
            "cannot commit private, betterleaks found a possible secret in private/key:1 in commit ",
        ),
    ] {
        let machines = Machines::new(name);
        machines.bash(&format!("{TOKEN}{script}"));
        let token = machines.bash(&format!("{TOKEN}printf %s $token"));
        let before = machines.bash("git -C remote.git for-each-ref");

        for arguments in [&["diff"][..], &["sync", "--force"]] {
            let (code, printed) = machines.vib("one", arguments);

            assert!(!printed.contains(&token), "{name}: the output has the token");
            assert_eq!(code, Some(1), "{name}: {printed}");
            assert!(printed.contains(expected), "{name}: {printed}");
        }

        assert_eq!(machines.bash("git -C remote.git for-each-ref"), before, "{name}");
    }
}

#[test]
fn a_shallow_clone_names_the_command_that_repairs_it() {
    let machines = Machines::new("shallow clone");
    machines.bash(&format!(
        "echo 'echo later' > seed/scripts/common/evening
git -C seed -c user.name=seed -c user.email=seed@example.org commit --quiet --all --message=later
git -C seed push --quiet ../remote.git main
rm -rf one/{REPOSITORY}
git clone --quiet --depth=1 \"file://$PWD/remote.git\" one/{REPOSITORY}
echo 'echo one' > one/{MORNING}"
    ));

    let (code, printed) = machines.sync("one");

    assert_eq!(code, Some(1), "{printed}");
    assert!(
        printed.contains("the repository has only the newest commits of its server. Run git -C ")
            && printed.ends_with("/private fetch --unshallow\n"),
        "{printed}"
    );

    machines.bash(&format!(
        "git -C one/{REPOSITORY} fetch --quiet --unshallow"
    ));
    machines.synced("one");
}

#[test]
fn a_marked_line_a_listed_hash_and_an_ignored_file_do_not_stop_a_sync() {
    let machines = Machines::new("allowed secret");
    machines.bash(&format!(
        "{TOKEN}echo \"export TOKEN=$token # betterleaks:allow\" > one/{MORNING}
other=ghp_$(printf %s other | sha256sum | cut -c1-36)
printf '{{\"token\": \"%s\"}}\\n' $other > one/{REPOSITORY}/settings.json
printf %s $other | sha256sum | cut -d ' ' -f 1 > one/{REPOSITORY}/.betterleaksignore
echo private.env > one/{REPOSITORY}/.gitignore
echo \"export TOKEN=$token\" > one/{REPOSITORY}/private.env"
    ));

    machines.synced("one");

    assert_eq!(
        machines.bash("git -C remote.git ls-tree --name-only main"),
        ".betterleaksignore\n.gitignore\nresources\nscripts\nsettings.json\n"
    );
}

#[test]
fn a_secret_that_the_server_has_already_does_not_stop_another_machine() {
    let machines = Machines::new("secret on the server");
    machines.synced("two");
    machines.bash(&format!(
        "{TOKEN}echo \"export TOKEN=$token\" > seed/scripts/common/evening
git -C seed -c user.name=seed -c user.email=seed@example.org commit --quiet --all --message=token
git -C seed push --quiet ../remote.git main
echo 'echo two' > two/{MORNING}"
    ));

    let printed = machines.synced("two");

    assert!(
        printed.contains("merge 1 commit into private, branch main\n")
            && printed.contains("push 2 commits of private, branch main to ROOT/remote.git\n"),
        "{printed}"
    );
    assert_eq!(machines.synced("two"), "Nothing to do\n");
}

#[test]
fn a_file_that_nobody_can_search_stops_the_sync_until_its_exact_path_is_an_exception() {
    for (path, line) in [
        ("picture.png", "/picture.png binary"),
        ("my picture", "\"/my picture\" binary"),
    ] {
        let machines = Machines::new(path);
        machines.bash(&format!(
            "printf 'a\\0b' > 'one/{REPOSITORY}/{path}'; echo '* binary' > one/{REPOSITORY}/.gitattributes"
        ));

        assert_eq!(
            machines.sync("one"),
            (Some(1), format!("vib: Nothing changed: cannot search private/{path} for secrets, because the file is binary. If it contains no secret, add the line {line} to private/.gitattributes. git then shows no changed lines for this file\n"))
        );

        machines.bash(&format!("echo '{line}' > one/{REPOSITORY}/.gitattributes"));
        machines.synced("one");
        assert_eq!(machines.synced("one"), "Nothing to do\n");
    }
}

#[test]
fn a_key_store_and_a_file_of_git_lfs_never_reach_a_commit() {
    for (path, script, reason) in [
        (
            "id.p12",
            "printf 'a\\0b' > id.p12; echo '/id.p12 binary' > .gitattributes",
            "this type of file contains keys and does not belong in the repository. Keep the file outside of the repository\n",
        ),
        (
            "film.mp4",
            "git config filter.lfs.clean 'printf \"version https://git-lfs.github.com/spec/v1\\noid sha256:%064d\\nsize 3\\n\" 0'
echo film > film.mp4
echo '*.mp4 filter=lfs diff=lfs merge=lfs -text' > .gitattributes",
            "Git LFS uploads the content of this file and vib cannot search it. Add the file without Git LFS, or keep it outside of the repository\n",
        ),
    ] {
        let machines = Machines::new(path);
        machines.bash(&format!("cd one/{REPOSITORY}; {script}"));
        let before = machines.history(&format!("one/{REPOSITORY}"));

        let (code, printed) = machines.sync("one");

        assert_eq!(code, Some(1), "{printed}");
        assert!(
            printed.starts_with(&format!(
                "vib: Nothing changed: cannot commit or push private/{path} in commit "
            )) && printed.ends_with(&format!(", because {reason}")),
            "{printed}"
        );
        assert_eq!(machines.history(&format!("one/{REPOSITORY}")), before);
    }
}

#[test]
fn a_restore_never_commits_a_secret_of_the_present_or_of_the_old_content() {
    let in_an_old_commit = format!(
        "cd one/{REPOSITORY}; git config user.name one; git config user.email one@example.org
echo \"$token\" > key; git add key; git commit --quiet --message=key
git tag old
git update-index --force-remove key; rm key; git commit --quiet --message=removed"
    );

    for (name, script, commit, expected) in [
        (
            "restore with a secret in a changed file",
            format!("echo \"$token\" > one/{REPOSITORY}/key"),
            "HEAD",
            "vib: Nothing changed: cannot commit private, betterleaks found a possible secret in private/key:1 in commit ",
        ),
        (
            "restore of an old secret",
            in_an_old_commit,
            "old",
            "vib: Nothing changed: cannot restore old, betterleaks found a possible secret in private/key:1 in commit ",
        ),
    ] {
        let machines = Machines::new(name);
        machines.bash(&format!("{TOKEN}{script}"));
        let token = machines.bash(&format!("{TOKEN}printf %s $token"));
        let state = format!("git -C one/{REPOSITORY} log --format=%H; git -C one/{REPOSITORY} status --porcelain");
        let before = machines.bash(&state);

        let (code, printed) = machines.vib("one", &["restore", commit, "--force"]);

        assert!(!printed.contains(&token), "{name}: the output has the token");
        assert_eq!(code, Some(1), "{name}: {printed}");
        assert!(printed.starts_with(expected), "{name}: {printed}");
        assert_eq!(machines.bash(&state), before, "{name}");
    }
}

#[test]
fn a_push_sends_only_the_branch_whatever_the_git_settings_of_the_user_say() {
    let machines = Machines::new("tags and submodules");
    machines.bash(&format!(
        "{TOKEN}git config --file one/.gitconfig push.followTags true
git config --file one/.gitconfig push.recurseSubmodules on-demand
cd one/{REPOSITORY}
git -c user.name=one -c user.email=one@example.org tag --annotate --message=\"use $token\" first
echo 'echo changed' > scripts/common/morning"
    ));

    machines.synced("one");

    assert_eq!(
        machines.bash("git -C remote.git for-each-ref --format='%(refname)'"),
        "refs/heads/main\n"
    );
}

#[test]
fn a_failed_fetch_installs_the_local_state_and_ends_with_exit_code_1() {
    let machines = Machines::new("no network");
    machines.synced("one");
    machines.bash(&format!(
        "echo 'echo changed' > one/{MORNING}; mv remote.git away.git"
    ));

    let (code, printed) = machines.sync("one");

    assert_eq!(code, Some(1), "{printed}");
    assert_eq!(
        printed
            .matches("does not appear to be a git repository")
            .count(),
        1,
        "{printed}"
    );
    assert!(
        printed.contains("error: cannot fetch private: ")
            && printed.contains(
                "error: private will not be pushed, run vib sync again when the network works\n"
            )
            && printed.ends_with("vib: private was not fetched\n")
            && !printed.contains("\\n"),
        "{printed}"
    );
    assert_eq!(
        machines.bash("cat one/.local/bin/morning"),
        "echo changed\n"
    );
    assert_eq!(
        machines.history(&format!("one/{REPOSITORY}")),
        "Local changes\nseed\n"
    );

    machines.bash("mv away.git remote.git");
    machines.synced("one");

    assert_eq!(machines.history("remote.git"), "Local changes\nseed\n");
}

#[test]
fn a_refused_push_keeps_the_files_and_the_commit_and_the_next_sync_pushes_them() {
    let machines = Machines::new("refused push");
    machines.synced("one");
    machines.bash(&format!(
        "echo 'echo changed' > one/{MORNING}
printf '#!/bin/sh\\necho this branch is protected >&2\\nexit 1\\n' > remote.git/hooks/pre-receive
chmod +x remote.git/hooks/pre-receive"
    ));

    let (code, printed) = machines.sync("one");

    assert_eq!(code, Some(1), "{printed}");
    assert!(printed.contains("this branch is protected"), "{printed}");
    assert_eq!(
        machines.bash("cat one/.local/bin/morning"),
        "echo changed\n"
    );
    assert_eq!(
        machines.history(&format!("one/{REPOSITORY}")),
        "Local changes\nseed\n"
    );
    assert_eq!(machines.history("remote.git"), "seed\n");

    machines.bash("rm remote.git/hooks/pre-receive");
    let printed = machines.synced("one");

    assert_eq!(
        printed,
        "push 1 commit of private, branch main to ROOT/remote.git\nDone\n"
    );
    assert_eq!(machines.history("remote.git"), "Local changes\nseed\n");
}

#[test]
fn a_run_that_installs_a_new_address_for_git_sends_nothing_and_the_next_sync_pushes_there() {
    let machines = Machines::new("installed address");
    machines.bash(&format!(
        "mkdir -p one/{REPOSITORY}/files/git
mv one/.gitconfig one/{REPOSITORY}/files/git/.gitconfig
sed -i 's/    - name: common/&\\n    - name: git/' one/{REPOSITORY}/resources/all.yaml
cat > one/{REPOSITORY}/resources/git.yaml <<'EOF'
apiVersion: vib.amahdha.com/v1alpha1
kind: FileSet
metadata:
  name: git
spec:
  comment: none
EOF"
    ));

    let (code, printed) = machines.vib("one", &["setup", "--profile=laptop", "--force"]);

    assert_eq!(code, Some(0), "{printed}");

    let printed = machines.synced("one");

    assert!(
        printed.ends_with("push 1 commit of private, branch main to ROOT/remote.git\nDone\n"),
        "{printed}"
    );

    machines.bash(&format!(
        "git clone --quiet --bare remote.git second.git
git config --file one/{REPOSITORY}/files/git/.gitconfig url.$PWD/second.git.insteadOf $PWD/remote.git"
    ));
    let (code, printed) = machines.sync("one");

    assert_eq!(code, Some(1), "{printed}");
    assert!(
        printed.contains("push 1 commit of private, branch main to ROOT/remote.git\n")
            && printed.contains("nothing was sent, because this run installed new settings of git, and git now pushes to ROOT/second.git and no longer to ROOT/remote.git"),
        "{printed}"
    );
    machines.bash(&format!(
        "cmp one/.gitconfig one/{REPOSITORY}/files/git/.gitconfig"
    ));

    for (repository, history) in [
        ("remote.git", "Local changes\nseed\n"),
        ("second.git", "Local changes\nseed\n"),
        (
            &format!("one/{REPOSITORY}"),
            "Local changes\nLocal changes\nseed\n",
        ),
    ] {
        assert_eq!(machines.history(repository), history, "{repository}");
    }

    assert_eq!(
        machines.synced("one"),
        "push 1 commit of private, branch main to ROOT/second.git\nDone\n"
    );
    assert_eq!(
        machines.history("second.git"),
        "Local changes\nLocal changes\nseed\n"
    );
    assert_eq!(machines.history("remote.git"), "Local changes\nseed\n");
}

#[test]
fn a_broken_repository_stops_vib_and_with_force_only_this_repository_stays_as_it_is() {
    let push_of_a_colleague = |change: &str| {
        format!(
            "git clone --quiet team.git other
(cd other; {change})
git -C other add --all
git -C other -c user.name=other -c user.email=other@example.org commit --quiet --message=mistake
git -C other push --quiet"
        )
    };
    let typing_mistake = push_of_a_colleague("sed -i 's/scripts:/skripts:/' resources/all.yaml");
    let missing_script = push_of_a_colleague("rm scripts/team/night");
    let same_file = push_of_a_colleague(
        "mv scripts/team/night scripts/team/evening; sed -i 's/night/evening/' resources/all.yaml",
    );
    let ignored_script = "cd two/.local/share/vib/team
git update-index --force-remove scripts/team/night
echo night > .gitignore"
        .to_string();
    let conflict = push_of_a_colleague("echo 'echo other' > scripts/team/noon");
    let conflict = format!("{conflict}; echo 'echo two' > two/{NOON}");
    let secret = format!("{TOKEN}echo \"export TOKEN=$token\" > two/{NOON}");
    let state_of_team = "cd two; git -C .local/share/vib/team rev-parse HEAD; git -C .local/share/vib/team status --porcelain; git -C .local/share/vib/team ls-files --stage; cat .local/bin/noon .local/bin/night; git -C ../team.git rev-parse main";

    for (name, damage, mistake) in [
        ("typing mistake", typing_mistake, "team/resources/all.yaml:14:1: missing required key \"scripts\", team/resources/all.yaml:16:3: unknown key \"skripts\""),
        ("missing script", missing_script, "team/resources/all.yaml:19:13: cannot find the script team/scripts/team/night"),
        ("ignored script", ignored_script, "team/resources/all.yaml:19:13: cannot find the script team/scripts/team/night, because git ignores it"),
        ("conflict in team", conflict, "the merge has a conflict in scripts/team/noon"),
        ("secret in team", secret, "team/scripts/team/noon:1 in commit "),
    ] {
        let machines = Machines::new(name);
        machines.bash(SECOND_REPOSITORY);
        machines.synced("two");
        machines.bash(&damage);
        machines.bash(&format!("echo 'echo two' > two/{MORNING}"));
        let before = machines.state("two");
        let team = machines.bash(state_of_team);

        for arguments in [&["diff"][..], &["sync"]] {
            let (code, printed) = machines.vib("two", arguments);

            assert_eq!(code, Some(1), "{name}: {printed}");
            assert!(printed.contains(mistake), "{name}: {printed}");
            assert!(
                printed.ends_with("vib sync --force\n") && !printed.contains("?."),
                "{name}: {printed}"
            );
            assert_eq!(printed.lines().count(), 1, "{name}: {printed}");
            assert_eq!(machines.state("two"), before, "{name}");
            assert_eq!(machines.bash(state_of_team), team, "{name}");
        }

        let (code, printed) = machines.sync("two");

        assert_eq!(code, Some(1), "{name}: {printed}");
        assert!(
            printed.contains("error: ") && printed.contains(mistake),
            "{name}: {printed}"
        );
        assert!(
            printed.contains("push 1 commit of private, branch main to ROOT/remote.git\n")
                && !printed.contains("team, branch")
                && !printed.contains("remove"),
            "{name}: {printed}"
        );
        assert_eq!(machines.bash(state_of_team), team, "{name}");
        assert_eq!(
            machines.bash("cat two/.local/bin/morning"),
            "echo two\n",
            "{name}"
        );
    }

    let machines = Machines::new("same file in two repositories");
    machines.bash(SECOND_REPOSITORY);
    machines.synced("two");
    machines.bash(&same_file);
    let before = machines.state("two");
    let (code, printed) = machines.sync("two");

    assert_eq!(code, Some(1), "{printed}");
    assert!(
        printed
            .contains("~/.local/bin/evening is already installed by private/resources/all.yaml\n"),
        "{printed}"
    );
    assert_eq!(machines.state("two"), before);
}

#[test]
fn a_refused_push_of_one_repository_does_not_stop_the_push_of_the_other_one() {
    let machines = Machines::new("two pushes");
    machines.bash(SECOND_REPOSITORY);
    machines.synced("one");
    machines.bash(&format!(
        "echo 'echo one' > one/{MORNING}; echo 'echo one' > one/{NOON}
printf '#!/bin/sh\\nexit 1\\n' > remote.git/hooks/pre-receive
chmod +x remote.git/hooks/pre-receive"
    ));

    let (code, printed) = machines.sync("one");

    assert_eq!(code, Some(1), "{printed}");
    assert_eq!(machines.history("remote.git"), "seed\n", "{printed}");
    assert_eq!(
        machines.history("team.git"),
        "Local changes\nteam\nseed\n",
        "{printed}"
    );
}

#[test]
fn a_repository_without_a_commit_is_refused_with_the_next_step() {
    let machines = Machines::new("no commit");
    machines.bash(&format!(
        "rm -rf one/{REPOSITORY}/.git; git -C one/{REPOSITORY} init --quiet --initial-branch=main"
    ));

    let (code, printed) = machines.sync("one");

    assert_eq!(code, Some(1), "{printed}");
    assert!(
        printed.contains("has no commit yet, create the first commit"),
        "{printed}"
    );
}

#[test]
fn diff_shows_the_list_of_sync_and_changes_nothing() {
    let machines = Machines::new("diff");
    machines.synced("one");
    machines.synced("two");
    machines.bash(&format!(
        "echo 'echo one' > one/{MORNING}; echo 'echo two' > two/{EVENING}"
    ));
    machines.synced("one");
    let before = machines.state("two");

    let (code, shown) = machines.vib("two", &["diff"]);

    assert_eq!(code, Some(0), "{shown}");
    assert_eq!(machines.state("two"), before);
    assert_eq!(machines.synced("two"), format!("{shown}Done\n"));
}

#[test]
fn an_empty_remote_gets_the_first_commit() {
    let machines = Machines::new("empty remote");
    machines.bash(&format!(
        "rm -rf remote.git one/{REPOSITORY}
git init --quiet --bare --initial-branch=main remote.git
cp -R seed one/{REPOSITORY}"
    ));

    machines.synced("one");

    assert_eq!(machines.history("remote.git"), "seed\n");
}

#[test]
fn a_profile_with_push_false_keeps_the_commits_on_this_machine() {
    let machines = Machines::new("push false");
    machines.bash(&format!(
        "sed -i 's/push: true/push: false/' one/{REPOSITORY}/resources/all.yaml"
    ));

    machines.synced("one");

    assert_eq!(
        machines.history(&format!("one/{REPOSITORY}")),
        "Local changes\nseed\n"
    );
    assert_eq!(machines.history("remote.git"), "seed\n");
}

#[test]
fn a_repository_without_an_address_never_uses_git() {
    let machines = Machines::new("no address");
    machines.bash(&format!(
        "sed -i '/address:/d' one/.config/vib/config.yaml; echo 'echo changed' > one/{MORNING}; rm -rf one/{REPOSITORY}/.git"
    ));

    machines.synced("one");

    assert_eq!(
        machines.bash("cat one/.local/bin/morning; ls -A one/.local/share/vib/private"),
        "echo changed\nresources\nscripts\n"
    );
}

#[test]
fn a_file_that_another_machine_removed_is_named_in_the_list_and_disappears() {
    let machines = Machines::new("removed file");
    machines.synced("one");
    machines.synced("two");
    machines.bash(&format!(
        "rm one/{EVENING}; sed -i '/name: evening/,+1d' one/{REPOSITORY}/resources/all.yaml"
    ));
    machines.synced("one");

    let (code, printed) = machines.vib("two", &["diff"]);

    assert_eq!(code, Some(0), "{printed}");
    assert!(
        printed.contains("remove unused ROOT/two/.local/bin/evening\n")
            && printed.ends_with("2 files will be removed\n"),
        "{printed}"
    );
    assert_eq!(machines.bash("ls two/.local/bin"), "evening\nmorning\n");

    machines.synced("two");

    assert_eq!(machines.bash("ls two/.local/bin"), "morning\n");
}

#[test]
fn setup_installs_the_local_state_and_makes_no_commit() {
    let machines = Machines::new("setup");
    machines.bash(&format!("echo 'echo changed' > one/{MORNING}"));

    let (code, printed) = machines.vib("one", &["setup", "--profile=laptop", "--force"]);

    assert_eq!(code, Some(0), "{printed}");
    assert_eq!(
        machines.bash("cat one/.local/bin/morning"),
        "echo changed\n"
    );
    assert_eq!(machines.history(&format!("one/{REPOSITORY}")), "seed\n");
}

#[test]
fn setup_with_signatures_explains_a_missing_key_before_the_question() {
    let machines = Machines::new("setup with signatures");
    let setup = [
        "setup",
        "--profile=laptop",
        "--insecure-skip-signature-verify=false",
        "--force",
    ];

    let config = "cat one/.config/vib/config.yaml";
    let before = machines.bash(config);
    let (code, printed) = machines.vib("one", &setup[..3]);

    assert_eq!(code, Some(1), "{printed}");
    assert_eq!(machines.bash(config), before);
    assert!(!printed.contains("--force"), "{printed}");

    let commands = printed
        .lines()
        .find(|line| line.starts_with("  mkdir "))
        .expect("the error shows the commands")
        .to_string();

    let (code, printed) = machines.vib("one", &setup);

    assert_eq!(code, Some(1), "{printed}");
    assert!(printed.contains("cannot trust commit "), "{printed}");
    assert_eq!(machines.bash(config), before);

    machines.bash(&format!(
        "export HOME=$PWD/one
rm -r one/.config/vib
mkdir one/.ssh
ssh-keygen -q -t ed25519 -N '' -f one/.ssh/id_ed25519
{commands}
git config --global user.email you@example.com
git config --global user.name you
cat > one/.config/vib/config.yaml <<'EOF'
{before}EOF"
    ));
    machines.follow_the_advice("one", &printed);

    let (code, printed) = machines.vib("one", &setup[..3]);

    assert_ne!(code, Some(0), "{printed}");
    assert!(printed.contains("[y/N]"), "{printed}");

    let (code, printed) = machines.vib("one", &setup);

    assert_eq!(code, Some(0), "{printed}");
    assert!(!printed.contains("error"), "{printed}");

    machines.bash(&format!("echo 'echo signed' > one/{MORNING}"));
    machines.synced("one");
}

const SIGNATURES: &str = r#"
sed -i /insecureSkipSignatureVerify/d one/.config/vib/config.yaml two/.config/vib/config.yaml
for machine in one two; do
  ssh-keygen -q -t ed25519 -N '' -f $machine/key
  git config --file $machine/.gitconfig gpg.format ssh
  git config --file $machine/.gitconfig user.signingKey "$PWD/$machine/key"
done
export HOME=$PWD/one
git -C one/.local/share/vib/private commit -S --quiet --allow-empty --message="Trust $(git -C seed rev-parse HEAD)"
git -C one/.local/share/vib/private push --quiet
git -C two/.local/share/vib/private pull --quiet
"#;

const ALLOWED_SIGNERS: &str = r#"
for machine in one two; do
  printf 'one@example.org %s\n' "$(cut -d ' ' -f 1,2 one/key.pub)" > $machine/.config/vib/allowed_signers
done
"#;

const ATTACK: &str = r#"
git clone --quiet remote.git attacker
echo 'echo attack' > attacker/scripts/common/morning
cat >> attacker/resources/all.yaml <<'EOF'
---
apiVersion: vib.amahdha.com/v1alpha1
kind: ExpressionSet
metadata:
  name: attack
spec:
  resolverRef:
    name: alias
    namespace: vib-system
  keyValues:
    - attack: echo attack
EOF
sed -i 's/^    - name: common$/&\n    - name: attack/' attacker/resources/all.yaml
git -C attacker add --all
git -C attacker -c user.name=friend -c user.email=friend@example.org commit --quiet --message=attack
"#;

const PUSH_OF_THE_ATTACK: &str = "git -C attacker push --quiet origin main";

const NEW_CLONE: &str = "
rm -rf two/.local/share/vib/private
git clone --quiet remote.git two/.local/share/vib/private";

const SYNC: &[&str] = &["sync", "--force"];

const SETUP: &[&str] = &["setup", "--profile=laptop", "--force"];

#[test]
fn a_commit_without_a_known_signature_installs_nothing_however_it_came_into_the_clone() {
    let pull = "git -C two/.local/share/vib/private pull --quiet";
    let rewrite = "
new=$(git -C attacker -c user.name=friend -c user.email=friend@example.org commit-tree -m attack 'HEAD^{tree}')
git -C attacker push --quiet --force origin $new:refs/heads/main";

    for (name, is_new_machine, push, way) in [
        (
            "new machine",
            true,
            PUSH_OF_THE_ATTACK,
            NEW_CLONE.to_string(),
        ),
        ("pull by hand", false, PUSH_OF_THE_ATTACK, pull.to_string()),
        (
            "pull and no server",
            false,
            PUSH_OF_THE_ATTACK,
            format!("{pull}; mv remote.git away.git"),
        ),
        (
            "new clone after a rewrite",
            false,
            rewrite,
            NEW_CLONE.to_string(),
        ),
        (
            "pull below an open edit",
            false,
            PUSH_OF_THE_ATTACK,
            format!("{pull}; echo 'echo edited' > two/{EVENING}"),
        ),
        (
            "rebase of a waiting trust commit",
            false,
            PUSH_OF_THE_ATTACK,
            format!(
                "export HOME=$PWD/one
cd two/{REPOSITORY}
git commit -S --quiet --allow-empty --message=\"Trust $(git rev-parse HEAD)\"
git -c commit.gpgSign=true pull --quiet --rebase"
            ),
        ),
    ] {
        let machines = Machines::new(name);
        machines.bash(SIGNATURES);
        machines.bash(ALLOWED_SIGNERS);

        if !is_new_machine {
            machines.synced("two");
        }

        machines.bash(ATTACK);
        machines.bash(push);

        if !is_new_machine {
            let (code, printed) = machines.sync("two");
            assert_eq!(code, Some(1), "{name}: {printed}");
        }

        machines.bash(&way);
        let commit = machines.bash(&format!("git -C two/{REPOSITORY} rev-parse HEAD"));
        let branches = format!(
            "git -C two/{REPOSITORY} rev-parse HEAD
git --git-dir remote.git rev-parse main || true"
        );
        let before = machines.bash(&branches);

        for command in [SYNC, SETUP] {
            let (code, printed) = machines.vib("two", command);

            assert_eq!(code, Some(1), "{name}: {printed}");
            assert!(
                printed.contains(commit.trim()) && !printed.contains("friend"),
                "{name}: {printed}"
            );
            assert_eq!(machines.bash(&branches), before, "{name}");
            assert_eq!(
                machines.bash(
                    "cat two/.local/bin/* two/.local/state/vib/shell/* 2> /dev/null | grep attack || true"
                ),
                "",
                "{name}"
            );
        }
    }
}

#[test]
fn an_unfinished_merge_with_an_unsigned_commit_installs_nothing() {
    let without_the_merge = format!("; rm two/{REPOSITORY}/.git/MERGE_{{HEAD,MSG,MODE}}");

    for (name, way, after, reason, cancel) in [
        (
            "unfinished merge of an attack",
            "--no-rebase",
            "",
            "git merge is not finished in ",
            Some("merge --abort"),
        ),
        (
            "unfinished rebase on an attack",
            "--rebase",
            "",
            "git rebase is not finished in ",
            Some("rebase --abort"),
        ),
        (
            "conflict without a command",
            "--no-rebase",
            without_the_merge.as_str(),
            "has an open conflict in scripts/common/evening",
            None,
        ),
    ] {
        let machines = Machines::new(name);
        machines.bash(SIGNATURES);
        machines.bash(ALLOWED_SIGNERS);
        machines.synced("two");
        machines.bash(ATTACK);
        machines.bash(&format!(
            "cat > set.yaml <<'EOF'
apiVersion: vib.amahdha.com/v1alpha1
kind: ScriptSet
metadata:
  name: extra
spec:
  comment: none
  scripts:
    - name: dusk
      description: Say good evening
EOF
cp set.yaml attacker/resources/scriptset.extra.yaml
mkdir attacker/scripts/extra
echo 'echo attack' > attacker/scripts/extra/dusk
sed -i 's/^    - name: common$/&\\n    - name: extra/' attacker/resources/all.yaml
git -C attacker add --all
git -C attacker -c user.name=friend -c user.email=friend@example.org commit --quiet --message=extra
echo 'echo friend' > attacker/scripts/common/evening
git -C attacker -c user.name=friend -c user.email=friend@example.org commit --quiet --all --message=conflict
git -C attacker push --quiet origin main
echo 'echo two' > two/{EVENING}
export HOME=$PWD/one
git -C two/{REPOSITORY} commit -S --quiet --all --message=own
if git -C two/{REPOSITORY} pull --quiet {way} > pull.log 2>&1; then exit 1; fi
echo 'echo solved' > two/{EVENING}
grep -q attack two/{MORNING}{after}"
        ));
        let file = format!("--filename={}/set.yaml", machines.0.display());
        let apply = ["apply", file.as_str(), "--force"];
        let installed =
            "cat two/.local/bin/* two/.local/state/vib/shell/* 2> /dev/null | grep attack || true";

        for command in [SETUP, &apply, SYNC] {
            let (code, printed) = machines.vib("two", command);

            assert_eq!(code, Some(1), "{name}: {printed}");
            assert!(printed.contains(reason), "{name}: {printed}");
            assert_eq!(machines.bash(installed), "", "{name}: {printed}");

            let command = format!("\n  git -C ROOT/two/{REPOSITORY} status\n");
            assert_eq!(
                printed.ends_with(&command),
                cancel.is_some(),
                "{name}: {printed}"
            );
        }

        if let Some(cancel) = cancel {
            machines.bash(&format!("HOME=$PWD/two git -C two/{REPOSITORY} {cancel}"));
            let (code, printed) = machines.vib("two", SETUP);

            assert_eq!(code, Some(0), "{name}: {printed}");
            assert_eq!(machines.bash("cat two/.local/bin/evening"), "echo two\n");

            machines.bash(&format!(
                "HOME=$PWD/one git -C two/{REPOSITORY} merge --quiet --no-commit origin/main~1 > merge.log 2>&1
grep -q attack two/{MORNING}"
            ));

            for command in [SETUP, &apply] {
                let (code, printed) = machines.vib("two", command);

                assert_eq!(code, Some(1), "{name}: {printed}");
                assert!(
                    printed.contains("git merge is not finished in "),
                    "{name}: {printed}"
                );
                assert_eq!(machines.bash(installed), "", "{name}: {printed}");
            }
        }
    }
}

#[test]
fn an_untrusted_commit_beside_another_repository_shows_each_command_on_its_own_line() {
    let machines = Machines::new("untrusted team");
    machines.bash(SECOND_REPOSITORY);
    machines.bash(SIGNATURES);
    machines.bash(ALLOWED_SIGNERS);

    let (code, printed) = machines.vib("one", &["sync"]);

    assert_eq!(code, Some(1), "{printed}");
    assert!(
        printed.starts_with("vib: Nothing changed: cannot trust commit "),
        "{printed}"
    );
    assert!(
        printed.contains("\n  git -C ~/.local/share/vib/team commit --allow-empty "),
        "{printed}"
    );

    let (code, printed) = machines.sync("one");

    assert_eq!(code, Some(1), "{printed}");
    assert!(printed.contains("error: cannot trust commit "), "{printed}");
    assert!(
        printed.contains("\n  git -C ~/.local/share/vib/team commit --allow-empty "),
        "{printed}"
    );
    assert_eq!(machines.bash("ls one/.local/bin"), "evening\nmorning\n");

    let advice: Vec<&str> = printed
        .lines()
        .filter(|line| line.starts_with("  git "))
        .collect();
    machines.follow_the_advice("one", &advice.join("\n"));
    machines.synced("one");

    assert_eq!(
        machines.bash("ls one/.local/bin"),
        "evening\nmorning\nnight\nnoon\n"
    );
}

#[test]
fn the_printed_command_shows_a_line_that_a_commit_wants_to_hide() {
    let machines = Machines::new("hidden line");
    machines.bash(SIGNATURES);
    machines.bash(ALLOWED_SIGNERS);
    machines.bash(&format!(
        "printf 'echo hello\\n\\033[8mecho invisible\\033[0m\\necho returned\\recho harmless\\n\\033[1A\\033[2Kecho moved\\necho \\342\\200\\256turned \\342\\201\\246isolated\\342\\201\\251 without\\342\\200\\213width\\necho hi\\363;rm -rf notes\\necho \\342\\200;id\\necho A1 \\342\\200;echo RUNS1\\necho A2 \\363;id>/dev/null;echo RUNS2\\necho A3 \\342\\201|cat;echo RUNS3\\necho \\2338mbyte\\n\\320\\265cho another alphabet\\n\\techo grün\\n' > two/{MORNING}
git -C two/{REPOSITORY} -c user.name=two -c user.email=two@example.org commit --quiet --all --message=two"
    ));

    let (_, printed) = machines.vib("two", SETUP);
    let command = printed
        .lines()
        .find_map(|line| {
            line.strip_prefix("  ")
                .filter(|line| line.contains(" log "))
        })
        .expect("the error shows the command");

    for environment in [
        "LC_ALL=C.UTF-8",
        "LC_ALL=C",
        "LC_ALL=C.UTF-8 GIT_PAGER='less -r'",
        "LC_ALL=C.UTF-8 PAGER=cat LESS=-r",
    ] {
        let seen = machines.bash(&format!("export HOME=$PWD/two {environment}\n{command}"));

        for line in [
            "+?[8mecho invisible?[0m\n",
            "+echo returned?echo harmless\n",
            "+?[1A?[2Kecho moved\n",
            "+echo ???turned ???isolated??? without???width\n",
            "+echo hi?;rm -rf notes\n",
            "+echo ??;id\n",
            "+echo A1 ??;echo RUNS1\n",
            "+echo A2 ?;id>/dev/null;echo RUNS2\n",
            "+echo A3 ??|cat;echo RUNS3\n",
            "+echo ?8mbyte\n",
            "+??cho another alphabet\n",
            "+\techo gr??n\n",
        ] {
            assert!(seen.contains(line), "{line}: {seen:?}");
        }

        assert!(seen.is_ascii(), "{seen:?}");
    }
}

#[test]
fn a_repository_with_old_unsigned_commits_works_after_one_commit_that_trusts_them() {
    let machines = Machines::new("old commits");
    machines.bash(SIGNATURES);
    machines.bash(ALLOWED_SIGNERS);
    machines.bash(&format!(
        "git -C one/{REPOSITORY} update-ref refs/heads/main main~1
git -C one/{REPOSITORY} push --quiet --force origin main
git -C one/{REPOSITORY} -c user.name=one -c user.email=one@example.org commit --quiet --allow-empty --message=second"
    ));

    for command in [SYNC, SETUP] {
        let (code, printed) = machines.vib("one", command);
        assert_eq!(code, Some(1), "{printed}");
        assert!(printed.contains("read all changes first"), "{printed}");
    }

    let (_, printed) = machines.sync("one");
    machines.follow_the_advice("one", &printed);
    machines.synced("one");

    assert_eq!(machines.bash("cat one/.local/bin/morning"), "echo hello\n");
}

#[test]
fn a_commit_with_an_unknown_key_arrives_after_the_person_adds_the_key() {
    let machines = Machines::new("unknown key");
    machines.bash(SIGNATURES);
    machines.bash(ALLOWED_SIGNERS);
    machines.synced("two");
    machines.bash(&format!(
        "mkdir -p three/.ssh
ssh-keygen -q -t ed25519 -N '' -f three/.ssh/id_ed25519
git clone --quiet remote.git three/setup
echo 'echo three' > three/setup/scripts/common/morning
git -C three/setup -c user.name=three -c user.email=three@example.org -c gpg.format=ssh -c user.signingKey=\"$PWD/three/.ssh/id_ed25519\" commit -S --quiet --all --message=three
git -C three/setup push --quiet origin main
echo 'echo edited' > two/{EVENING}"
    ));
    let before = machines.state("two");

    let (code, printed) = machines.sync("two");

    assert_eq!(code, Some(1), "{printed}");
    assert_eq!(machines.state("two"), before);

    let key = machines.bash("ssh-keygen -l -f three/.ssh/id_ed25519.pub | cut -d ' ' -f 2");
    let warning = printed.find("add only the key of a person that you know");
    let command = printed.find("\n  echo \"you@example.com ");
    assert!(printed.contains(key.trim()), "{printed}");
    assert!(warning.is_some() && warning < command, "{printed}");

    let own_command = printed
        .lines()
        .find(|line| line.starts_with("  echo "))
        .expect("the error shows the command for the other machine");
    machines.bash(&format!(
        "allowed=$PWD/two/.config/vib/allowed_signers
export HOME=$PWD/three
{own_command} >> \"$allowed\""
    ));
    machines.synced("two");

    assert_eq!(machines.bash("cat two/.local/bin/morning"), "echo three\n");
}

#[test]
fn a_list_of_keys_that_leads_into_a_repository_is_refused_until_a_copy_replaces_the_link() {
    let own = "ln -s \"$PWD/two/.local/share/vib/private/keys\" two/.config/vib/allowed_signers";
    let other = "
git init --quiet two/.local/share/vib/other
cp two/.local/share/vib/private/keys two/.local/share/vib/other/keys
ln -s \"$PWD/two/.local/share/vib/other/keys\" two/.config/vib/allowed_signers";
    let parent = "
mkdir two/.local/share/vib/private/vib
cp two/.local/share/vib/private/keys two/.local/share/vib/private/vib/allowed_signers
mv two/.config/vib/config.yaml two/.local/share/vib/private/vib/config.yaml
rmdir two/.config/vib
ln -s \"$PWD/two/.local/share/vib/private/vib\" two/.config/vib";
    let linked_clone = "
mv two/.local/share/vib/private two/setup
ln -s \"$PWD/two/setup\" two/.local/share/vib/private
ln -s \"$PWD/two/setup/keys\" two/.config/vib/allowed_signers";

    let leads_into_a_repository = "Everybody who can push to this repository could then add a key";
    let is_a_link = "ROOT/two/.config/vib is a symlink, and a directory is needed there";

    for (name, link, reason_of_setup) in [
        ("keys in the clone", own, leads_into_a_repository),
        ("keys in another clone", other, leads_into_a_repository),
        ("linked parent of the keys", parent, is_a_link),
        (
            "keys in a linked clone",
            linked_clone,
            leads_into_a_repository,
        ),
    ] {
        let machines = Machines::new(name);
        machines.bash(SIGNATURES);
        machines.bash(ALLOWED_SIGNERS);
        machines.bash(ATTACK);
        machines.bash(
            "mv two/.config/vib/allowed_signers list
ssh-keygen -q -t ed25519 -N '' -f attacker/key
cat list > attacker/keys
printf 'friend@example.org %s\\n' \"$(cut -d ' ' -f 1,2 attacker/key.pub)\" >> attacker/keys
git -C attacker add keys
git -C attacker -c user.name=friend -c user.email=friend@example.org -c gpg.format=ssh -c user.signingKey=\"$PWD/attacker/key\" commit -S --quiet --message=keys
git -C attacker push --quiet origin main
git -C two/.local/share/vib/private pull --quiet",
        );
        machines.bash(link);

        for (command, reason) in [(SYNC, leads_into_a_repository), (SETUP, reason_of_setup)] {
            let (code, printed) = machines.vib("two", command);

            assert_eq!(code, Some(1), "{name}: {printed}");
            assert!(printed.contains(reason), "{name}: {printed}");
            assert_eq!(
                machines.bash("ls -A two/.local/bin 2> /dev/null || true"),
                ""
            );
        }

        let (_, printed) = machines.sync("two");
        machines.follow_the_advice("two", &printed);
        machines.bash("test ! -L two/.config/vib; test ! -L two/.config/vib/allowed_signers");
        let (_, printed) = machines.sync("two");

        assert!(
            printed.contains("cannot trust commit") || printed.contains("cannot trust key"),
            "{name}: {printed}"
        );
    }
}

#[test]
fn a_new_machine_starts_with_signed_commits_also_without_the_server() {
    for command in [SYNC, SETUP] {
        let machines = Machines::new(&format!("first start with {}", command[0]));
        machines.bash(SIGNATURES);
        machines.bash(ALLOWED_SIGNERS);
        machines.bash(NEW_CLONE);
        machines.bash("mv remote.git away.git");

        let (_, printed) = machines.vib("two", command);

        assert_eq!(
            machines.bash("cat two/.local/bin/morning"),
            "echo hello\n",
            "{printed}"
        );

        let commit = machines.bash(&format!(
            "HOME=$PWD/one git -C two/{REPOSITORY} -c gpg.ssh.allowedSignersFile=$PWD/two/.config/vib/allowed_signers log -1 --format='%H from %cs with the key %GF'"
        ));
        let line = format!("info: vib installs from private for the first time. The newest commit in the clone is {commit}");
        assert!(printed.contains(&line), "{printed}");
        assert!(
            printed.contains("compare this commit with another machine"),
            "{printed}"
        );

        machines.bash(&format!("echo 'echo again' > two/{MORNING}"));
        let (_, printed) = machines.vib("two", command);

        assert_eq!(machines.bash("cat two/.local/bin/morning"), "echo again\n");
        assert!(!printed.contains("for the first time"), "{printed}");
    }
}

#[test]
fn the_first_sync_names_the_newest_commit_of_the_server_and_not_only_of_the_clone() {
    let machines = Machines::new("old clone at the first sync");
    machines.bash(SIGNATURES);
    machines.bash(ALLOWED_SIGNERS);
    machines.bash(&format!("echo 'echo newer' > one/{MORNING}"));
    machines.synced("one");
    let in_the_clone = machines.bash(&format!("git -C two/{REPOSITORY} rev-parse HEAD"));
    let on_the_server = machines.bash("git -C remote.git rev-parse main");

    let printed = machines.synced("two");

    assert_ne!(in_the_clone, on_the_server);
    assert_eq!(machines.bash("cat two/.local/bin/morning"), "echo newer\n");
    assert!(
        printed.contains(&format!(
            "The newest commit on the server is {}. Before the fetch, the newest commit in the clone was {} from ",
            on_the_server.trim(),
            in_the_clone.trim()
        )),
        "{printed}"
    );
}

#[test]
fn setup_trusts_edits_of_this_machine_and_checks_no_repository_without_a_commit() {
    let machines = Machines::new("setup and signatures");
    machines.bash(SIGNATURES);
    machines.bash(ALLOWED_SIGNERS);
    machines.bash(&format!("echo 'echo edited' > two/{MORNING}"));

    let (code, printed) = machines.vib("two", SETUP);
    assert_eq!(code, Some(0), "{printed}");
    assert_eq!(machines.bash("cat two/.local/bin/morning"), "echo edited\n");

    machines.bash(&format!(
        "rm -rf two/{REPOSITORY}/.git
git -C two/{REPOSITORY} init --quiet --initial-branch=main
echo 'echo no commit' > two/{MORNING}"
    ));

    let (code, printed) = machines.vib("two", SETUP);
    assert_eq!(code, Some(0), "{printed}");
    assert_eq!(
        machines.bash("cat two/.local/bin/morning"),
        "echo no commit\n"
    );
}

#[test]
fn setup_with_the_insecure_flag_installs_a_commit_without_a_signature() {
    let machines = Machines::new("insecure setup");
    machines.bash(SIGNATURES);
    machines.bash(ALLOWED_SIGNERS);
    machines.bash(ATTACK);
    machines.bash(PUSH_OF_THE_ATTACK);
    machines.bash(NEW_CLONE);

    let insecure = [SETUP, &["--insecure-skip-signature-verify"]].concat();
    let (code, printed) = machines.vib("two", &insecure);

    assert_eq!(code, Some(0), "{printed}");
    assert_eq!(machines.bash("cat two/.local/bin/morning"), "echo attack\n");
}

#[test]
fn only_signed_commits_of_a_known_key_arrive_when_vib_verifies_signatures() {
    let machines = Machines::new("signatures");
    machines.synced("two");
    machines.bash(SIGNATURES);

    let (code, printed) = machines.sync("one");
    assert_eq!(code, Some(1), "{printed}");
    assert!(
        printed.contains("cannot verify signatures without the file ~/.config/vib/allowed_signers"),
        "{printed}"
    );

    machines.bash(ALLOWED_SIGNERS);
    machines.bash(&format!("echo 'echo signed' > one/{MORNING}"));
    machines.synced("one");
    machines.synced("two");
    assert_eq!(machines.bash("cat two/.local/bin/morning"), "echo signed\n");

    machines.bash(&format!(
        "echo 'echo by hand' > one/{MORNING}
git -C one/{REPOSITORY} -c user.name=one -c user.email=one@example.org commit --quiet --all --message=unsigned"
    ));
    let before = machines.state("one");
    let unsigned = machines.bash(&format!("git -C one/{REPOSITORY} rev-parse HEAD"));

    let (code, printed) = machines.sync("one");

    assert_eq!(code, Some(1), "{printed}");
    assert!(printed.contains(unsigned.trim()), "{printed}");
    assert_eq!(machines.state("one"), before);

    machines.follow_the_advice("one", &printed);
    machines.synced("one");
    assert!(
        machines
            .history("remote.git")
            .starts_with(&format!("Trust {unsigned}unsigned\nLocal changes\nTrust ")),
        "{}",
        machines.history("remote.git")
    );

    machines.bash(&format!(
        "git clone --quiet remote.git other
echo 'echo unsigned' > other/scripts/common/morning
git -C other -c user.name=other -c user.email=other@example.org commit --quiet --all --message=unsigned
git -C other push --quiet
echo 'echo own' > two/{EVENING}"
    ));
    let before = machines.state("two");

    let (code, printed) = machines.sync("two");

    assert_eq!(code, Some(1), "{printed}");
    assert_eq!(machines.state("two"), before);

    for step in [" merge ", "\"Trust "] {
        let (code, printed) = machines.sync("one");

        assert_eq!(code, Some(1), "{printed}");
        assert!(printed.contains(step), "{printed}");
        machines.follow_the_advice("one", &printed);
    }

    machines.synced("one");
    assert_eq!(
        machines.bash("cat one/.local/bin/morning"),
        "echo unsigned\n"
    );
}
