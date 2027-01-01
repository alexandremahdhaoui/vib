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
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

const COLUMNS: usize = 120;
const DOWN: &str = "\u{1b}[B";
const END_OF_A_FRAME: &str = "\u{1b}[?2026l";
const ENTER: &str = "\r";
const ESCAPE: &str = "\u{1b}";
const LEAVE_THE_SCREEN: &str = "\u{1b}[?1049l";
const PATIENCE: Duration = Duration::from_secs(60);
const ROWS: usize = 40;

const PROFILES: &str = "
apiVersion: vib.amahdha.com/v1alpha1
kind: Profile
metadata:
  name: laptop
spec:
  push: false
  shellFile: .bashrc
  refs:
    - name: aliases
---
apiVersion: vib.amahdha.com/v1alpha1
kind: Profile
metadata:
  name: server
spec:
  push: false
  refs: []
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
";

struct Home(PathBuf);

impl Home {
    fn new(name: &str) -> Self {
        let name = format!("{name}-{}", std::process::id());
        let home = Self(Path::new(env!("CARGO_TARGET_TMPDIR")).join(name));
        home.write(".local/share/vib/private/resources/all.yaml", PROFILES);
        home.write(".bashrc", "PS1='$ '\n");

        home
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        let directory = path.parent().expect("a file has a directory");
        std::fs::create_dir_all(directory).expect("the test creates the directory");
        std::fs::write(path, text).expect("the test writes the file");
    }

    fn with_config(self, profile: &str) -> Self {
        self.write(
            ".config/vib/config.yaml",
            &format!("defaultNamespace: private\nrepositories:\n  - namespace: private\n    profile: {profile}\n"),
        );

        self
    }

    fn text_of(&self, path: &str) -> Option<String> {
        std::fs::read_to_string(self.0.join(path)).ok()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Terminal {
    script: Child,
    keys: ChildStdin,
    output: Receiver<Vec<u8>>,
    seen: Vec<u8>,
}

impl Terminal {
    fn open(home: &Home, editor: &str) -> Self {
        let command = format!(
            "stty cols {COLUMNS} rows {ROWS}; '{}' setup",
            env!("CARGO_BIN_EXE_vib")
        );
        let mut script = Command::new("script")
            .args(["--quiet", "--command", &command, "/dev/null"])
            .env_clear()
            .env("EDITOR", editor)
            .env("HOME", &home.0)
            .env("PATH", "/usr/bin:/bin")
            .env("SHELL", "/bin/sh")
            .env("VIB_CRONTAB_PROGRAM", "/missing/crontab")
            .current_dir(&home.0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("the program script of util-linux opens the terminal");
        let keys = script.stdin.take().expect("the keyboard");
        let mut screen = script.stdout.take().expect("the screen");
        let (sender, output) = channel();

        std::thread::spawn(move || {
            let mut chunk = [0; 4096];

            while let Ok(count) = screen.read(&mut chunk) {
                if count == 0 || sender.send(chunk[..count].to_vec()).is_err() {
                    return;
                }
            }
        });

        Self {
            script,
            keys,
            output,
            seen: Vec::new(),
        }
    }

    fn press(&mut self, keys: &str) {
        self.keys
            .write_all(keys.as_bytes())
            .and_then(|()| self.keys.flush())
            .expect("the terminal takes the key");
    }

    fn shows(&mut self, wanted: &str) -> String {
        let deadline = Instant::now() + PATIENCE;

        loop {
            let frame = last_frame(&String::from_utf8_lossy(&self.seen));

            if frame.contains(wanted) {
                return frame;
            }

            let left = deadline.saturating_duration_since(Instant::now());
            let chunk = self.output.recv_timeout(left);
            self.seen.extend(
                chunk.unwrap_or_else(|_| panic!("the screen never shows {wanted:?}:\n{frame}")),
            );
        }
    }

    fn end(mut self) -> String {
        self.press("q");

        while let Ok(chunk) = self.output.recv_timeout(PATIENCE) {
            self.seen.extend(chunk);
        }

        let ended = self.script.wait().expect("the terminal ends");
        let text = String::from_utf8_lossy(&self.seen).into_owned();
        assert!(ended.success(), "{text}");

        text
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = self.script.kill();
        let _ = self.script.wait();
    }
}

fn last_frame(text: &str) -> String {
    let (complete, _) = text.rsplit_once(END_OF_A_FRAME).unwrap_or_default();
    let mut rows = vec![vec![' '; COLUMNS]; ROWS];
    let (mut row, mut column) = (0, 0);

    for piece in complete.split("\u{1b}[").skip(1) {
        let end = piece.find(|letter: char| letter.is_ascii_alphabetic());
        let (code, letters) = piece.split_at(end.map_or(piece.len(), |end| end + 1));

        if let Some(place) = code.strip_suffix('H') {
            let (line, place) = place.split_once(';').unwrap_or(("1", "1"));
            let number = |text: &str| text.parse::<usize>().map_or(0, |number| number - 1);
            (row, column) = (number(line), number(place));
        } else if code == "2J" || code == "?1049h" {
            rows = vec![vec![' '; COLUMNS]; ROWS];
        }

        for letter in letters.chars().filter(|letter| !letter.is_control()) {
            if let Some(cell) = rows.get_mut(row).and_then(|row| row.get_mut(column)) {
                *cell = letter;
            }

            column += 1;
        }
    }

    rows.iter()
        .map(|row| format!("\n{}", row.iter().collect::<String>().trim_end()))
        .collect()
}

#[test]
fn the_first_setup_asks_for_each_setting_and_changes_nothing_before_y() {
    let home = Home::new("first-setup");
    let mut terminal = Terminal::open(&home, "false");

    let overview = terminal.shows("0 of 3 settings ready");
    assert!(overview.contains("\n> repository   not set"), "{overview}");
    assert!(
        overview.contains("\n  profile      waiting   choose a repository first"),
        "{overview}"
    );

    terminal.press(ENTER);
    let repositories = terminal.shows("Which repository do you want to use on this machine?");
    assert!(
        repositories.contains("\n> private   ~/.local/share/vib/private"),
        "{repositories}"
    );

    terminal.press(ENTER);
    terminal.shows("Example: git@github.com:you/your-setup.git");
    terminal.press("https://invented-token@example.com/you/setup.git\r");
    let refused = terminal.shows("cannot use an address with a user name");
    assert!(!refused.contains("invented-token"), "{refused}");

    terminal.press(ENTER);
    let profiles = terminal.shows("Which profile of private do you want to use on this machine?");
    assert!(
        profiles.contains("\n> laptop   1 set     ~/.bashrc"),
        "{profiles}"
    );
    assert!(
        profiles.contains("\n  server   0 sets    no shell file"),
        "{profiles}"
    );

    terminal.press(ENTER);
    let review = terminal.shows("Review the changes");
    assert!(
        review.contains("create ~/.config/vib/config.yaml")
            || review.contains("/.config/vib/config.yaml"),
        "{review}"
    );
    assert_eq!(home.text_of(".config/vib/config.yaml"), None);

    terminal.press("n");
    let declined = terminal.shows("Press y to see the changes and apply them");
    assert!(declined.contains("ok        laptop, 1 set"), "{declined}");
    assert_eq!(home.text_of(".config/vib/config.yaml"), None);

    terminal.press("yy");
    terminal.shows("Review the changes");
    terminal.press("n");
    terminal.shows("Press y to see the changes and apply them");
    assert_eq!(home.text_of(".config/vib/config.yaml"), None);

    terminal.press("y");
    terminal.shows("Review the changes");
    terminal.press("y");
    terminal.shows("Done");
    terminal.press(ENTER);
    terminal.shows("Do you want to add another repository, for example of your team?");
    terminal.press("n");
    terminal.shows("Setup complete");

    let printed = terminal.end();
    let after_the_screen = printed.rsplit(LEAVE_THE_SCREEN).next().unwrap_or_default();
    assert!(after_the_screen.contains("Done"), "{after_the_screen}");
    assert_eq!(
        home.text_of(".config/vib/config.yaml").as_deref(),
        Some("defaultNamespace: private\nrepositories:\n  - namespace: private\n    profile: laptop\n")
    );
    assert!(home
        .text_of(".bashrc")
        .is_some_and(|text| text.contains("# >>> vib >>>")));

    let mut second = Terminal::open(&home, "false");
    let overview = second.shows("Everything is set up");
    assert!(
        overview.contains("\n> repository   ok        private, only on this computer"),
        "{overview}"
    );
    assert!(
        overview.contains("\n  shell file   ok        ~/.bashrc"),
        "{overview}"
    );
    second.end();
}

fn page_of_the_profiles(home: &Home, wanted: &str) -> Terminal {
    let mut terminal = Terminal::open(home, "false");

    terminal.shows("0 of 3 settings ready");
    terminal.press(ENTER);
    terminal.shows("Which repository do you want to use on this machine?");
    terminal.press(ENTER);
    terminal.shows("Example: git@github.com:you/your-setup.git");
    terminal.press(ENTER);
    terminal.shows(wanted);

    terminal
}

#[test]
fn a_repository_without_a_profile_says_so_and_enter_and_escape_go_on() {
    let home = Home::new("no-profile");
    let (_, set) = PROFILES
        .rsplit_once("---\n")
        .expect("the set is the last document");
    home.write(".local/share/vib/private/resources/all.yaml", set);

    let wanted = "The repository private has no profile yet.";
    let mut terminal = page_of_the_profiles(&home, wanted);
    let page = terminal.shows("q quit");
    assert!(page.contains("r refresh"), "{page}");
    assert!(!page.contains("select") && !page.contains("move"), "{page}");
    terminal.press(&format!("{ENTER}{DOWN}"));
    terminal.press(ESCAPE);
    terminal.shows("1 of 3 settings ready");
    terminal.end();

    assert_eq!(home.text_of(".config/vib/config.yaml"), None);
}

#[test]
fn enter_on_the_page_of_a_broken_repository_keeps_the_screen_open() {
    let home = Home::new("broken-repository");
    let resources = ".local/share/vib/private/resources/all.yaml";
    home.write(resources, "kind: [\n");

    let mut terminal = page_of_the_profiles(&home, "unclosed bracket");
    terminal.press(ENTER);
    terminal.press(ESCAPE);
    terminal.shows("1 of 3 settings ready");
    terminal.end();
}

#[test]
fn the_first_repository_of_a_config_without_a_default_namespace_chooses_the_shell_file() {
    let home = Home::new("no-default-namespace");
    home.write(
        ".local/share/vib/team/resources/all.yaml",
        &PROFILES.replace(".bashrc", ".zshrc"),
    );
    home.write(
        ".config/vib/config.yaml",
        "repositories:\n  - namespace: team\n    profile: laptop\n  - namespace: private\n    profile: laptop\n",
    );
    let mut terminal = Terminal::open(&home, "false");

    terminal.shows("not set");
    terminal.press(ENTER);
    terminal.shows("> team");
    terminal.press(&format!("{DOWN}{ENTER}"));
    terminal.shows("~/.zshrc");
    terminal.end();
}

#[test]
fn a_profile_with_a_typing_mistake_is_repaired_with_one_key() {
    let home = Home::new("wrong-profile").with_config("lapto");
    let mut terminal = Terminal::open(&home, "false");

    terminal.shows("error     lapto");
    terminal.press(DOWN);
    let explained = terminal.shows("Available profiles: laptop, server");
    assert!(
        explained.contains(
            "cannot find profile \"lapto\" in namespace \"private\", did you mean \"laptop\"?"
        ),
        "{explained}"
    );
    assert!(explained.contains("f use laptop"), "{explained}");

    terminal.press("f");
    terminal.shows("Review the changes");
    terminal.press("y");
    terminal.shows("Done");
    terminal.press(ENTER);
    terminal.shows("Everything is set up");
    terminal.end();

    assert!(home
        .text_of(".config/vib/config.yaml")
        .is_some_and(|text| text.contains("profile: laptop")));
}

#[test]
fn the_editor_opens_the_file_with_the_mistake_and_the_screen_reads_the_repaired_file() {
    let home = Home::new("wrong-file").with_config("laptop");
    let resources = ".local/share/vib/private/resources/all.yaml";
    home.write(
        resources,
        &PROFILES.replace("name: alias\n", "name: aliass\n"),
    );
    let mut terminal = Terminal::open(&home, "sed -i s/aliass/alias/");

    terminal.shows("error     laptop");
    terminal.press(DOWN);
    let explained = terminal.shows("unknown resolver \"aliass\"");
    assert!(
        explained.contains("private/resources/all.yaml:"),
        "{explained}"
    );

    terminal.press("e");
    terminal.shows("ok        laptop, 1 set");
    terminal.end();

    assert_eq!(home.text_of(resources).as_deref(), Some(PROFILES));
}

#[test]
fn an_edited_line_in_the_block_is_named_and_y_overwrites_the_block() {
    let home = Home::new("edited-block").with_config("laptop");
    let mut terminal = Terminal::open(&home, "false");
    terminal.shows("Press y to see the changes and apply them");
    terminal.press("y");
    terminal.shows("Review the changes");
    terminal.press("y");
    terminal.shows("Done");
    terminal.press(ENTER);
    terminal.shows("Everything is set up");
    terminal.end();

    let written = home.text_of(".bashrc").expect("the shell file");
    let edited = written.replace("# <<< vib <<<", "export EDITOR=vim\n# <<< vib <<<");
    home.write(".bashrc", &edited);

    let mut terminal = Terminal::open(&home, "false");
    terminal.shows("edited    ~/.bashrc");
    terminal.press("jj");
    let explained = terminal.shows("export EDITOR=vim");
    assert!(
        explained.contains("move them outside of the block"),
        "{explained}"
    );
    terminal.press("y");
    terminal.shows("Review the changes");
    terminal.press("y");
    terminal.shows("Done");
    terminal.press(ENTER);
    terminal.shows("Everything is set up");
    terminal.end();

    assert_eq!(home.text_of(".bashrc"), Some(written));
}
