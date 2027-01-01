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

const MARK: &str = "# Managed by vib. CronJob: ";

const WRITTEN: &str = ". Written line: ";

const DIRECTORY_OF_SCRIPTS: &str = "$HOME/.local/bin/";

#[derive(Debug, Clone, PartialEq)]
pub struct CronEntry {
    pub namespace: String,
    pub name: String,
    pub line: String,
}

#[derive(Debug, PartialEq)]
pub struct EditedEntry {
    pub namespace: String,
    pub name: String,
    pub line: String,
}

#[derive(Debug, PartialEq)]
pub struct ChangedTable {
    pub text: String,
    pub edited: Vec<EditedEntry>,
}

pub struct UnreadableLine {
    pub number: usize,
}

impl CronEntry {
    pub fn new(namespace: &str, name: &str, schedule: &str, script: &str) -> Self {
        Self {
            namespace: namespace.to_string(),
            name: name.to_string(),
            line: format!("{schedule} {DIRECTORY_OF_SCRIPTS}{script}"),
        }
    }

    pub fn is_up_to_date_in(&self, table: &str) -> bool {
        table.contains(&self.text())
    }

    pub fn has_a_mark_in(&self, table: &str) -> bool {
        table
            .lines()
            .filter_map(entry_in)
            .any(|other| other.is_the_job_of(self))
    }

    fn starts_the_script_of(&self, line: &str) -> bool {
        self.line
            .split_once(DIRECTORY_OF_SCRIPTS)
            .is_some_and(|(_, script)| {
                let path = format!("/.local/bin/{script}");
                let mut words = line.split_whitespace();

                words.any(|word| word.trim_matches(['"', '\'']).ends_with(&path))
            })
    }

    fn is_the_job_of(&self, other: &Self) -> bool {
        self.namespace == other.namespace && self.name == other.name
    }

    fn text(&self) -> String {
        let Self {
            namespace,
            name,
            line,
        } = self;

        format!("{MARK}{namespace}/{name}{WRITTEN}{line}\n{line}\n")
    }
}

fn entry_in(line: &str) -> Option<CronEntry> {
    let (job, line) = line.strip_prefix(MARK)?.split_once(WRITTEN)?;
    let (namespace, name) = job.split_once('/')?;

    Some(CronEntry {
        namespace: namespace.to_string(),
        name: name.to_string(),
        line: line.to_string(),
    })
}

pub fn has_an_entry(table: &[u8]) -> bool {
    table
        .split(|byte| *byte == b'\n')
        .any(|line| line.starts_with(MARK.as_bytes()))
}

pub fn changed_table(
    table: &str,
    wanted: &[CronEntry],
    is_managed: impl Fn(&str) -> bool,
) -> Result<ChangedTable, UnreadableLine> {
    let mut text = String::new();
    let mut edited = Vec::new();
    let mut written: Vec<&CronEntry> = Vec::new();
    let mut lines = table.split_inclusive('\n').enumerate().peekable();

    while let Some((position, line)) = lines.next() {
        if !line.starts_with(MARK) {
            text.push_str(line);
            continue;
        }

        let number = position + 1;
        let present = entry_in(line.trim_end_matches('\n')).ok_or(UnreadableLine { number })?;

        if !is_managed(&present.namespace) {
            text.push_str(line);
            continue;
        }

        let found = lines
            .next_if(|(_, next)| !next.starts_with(MARK) && present.starts_the_script_of(next))
            .map(|(_, next)| next.trim_end_matches('\n'))
            .unwrap_or_default();

        let job = wanted.iter().find(|job| job.is_the_job_of(&present));
        let wanted_line = job.map_or("", |job| job.line.as_str());

        if found != present.line && found != wanted_line {
            edited.push(EditedEntry {
                namespace: present.namespace.clone(),
                name: present.name.clone(),
                line: found.to_string(),
            });
        }

        let is_repeated = written.iter().any(|job| job.is_the_job_of(&present));

        if let Some(job) = job.filter(|_| !is_repeated) {
            text.push_str(&job.text());
            written.push(job);
        }
    }

    if !text.is_empty() && !text.ends_with('\n') && written.len() < wanted.len() {
        text.push('\n');
    }

    let added = wanted
        .iter()
        .filter(|job| !written.iter().any(|other| other.is_the_job_of(job)));
    text.extend(added.map(CronEntry::text));

    Ok(ChangedTable { text, edited })
}

#[cfg(test)]
mod tests {
    use super::*;

    const BACKUP: &str = "# Managed by vib. CronJob: private/backup. Written line: 0 3 * * * $HOME/.local/bin/backup\n0 3 * * * $HOME/.local/bin/backup\n";

    const OF_THE_TEAM: &str = "# Managed by vib. CronJob: team-a/report. Written line: @daily $HOME/.local/bin/report\n@daily $HOME/.local/bin/report\n";

    fn backup(schedule: &str) -> CronEntry {
        CronEntry::new("private", "backup", schedule, "backup")
    }

    fn changed(table: &str, wanted: &[CronEntry]) -> ChangedTable {
        changed_table(table, wanted, |namespace| namespace == "private")
            .unwrap_or_else(|line| panic!("line {} is unreadable", line.number))
    }

    #[test]
    fn a_new_job_stands_at_the_end_and_every_other_line_stays() {
        let own = "MAILTO=ada\n\n# my job\n*/5 * * * * date\n";
        let table = format!("{own}{OF_THE_TEAM}");

        for (before, after) in [
            ("", BACKUP.to_string()),
            (table.as_str(), format!("{table}{BACKUP}")),
            ("0 1 * * * date", format!("0 1 * * * date\n{BACKUP}")),
        ] {
            let changed = changed(before, &[backup("0 3 * * *")]);

            assert_eq!(changed.text, after);
            assert_eq!(changed.edited, []);
        }
    }

    #[test]
    fn a_changed_job_keeps_its_place_and_a_job_that_no_profile_lists_goes_away() {
        let table = format!("1 1 * * * first\n{BACKUP}2 2 * * * last\n");
        let moved = BACKUP.replace("0 3 * * *", "@daily");

        for (wanted, after) in [
            (vec![backup("0 3 * * *")], table.clone()),
            (
                vec![backup("@daily")],
                format!("1 1 * * * first\n{moved}2 2 * * * last\n"),
            ),
            (vec![], "1 1 * * * first\n2 2 * * * last\n".to_string()),
        ] {
            let changed = changed(&table, &wanted);

            assert_eq!(changed.text, after);
            assert_eq!(changed.edited, []);
        }
    }

    #[test]
    fn an_edited_line_is_named_and_a_removed_line_counts_as_edited() {
        let (mark, _) = BACKUP.split_once('\n').unwrap();

        for (line, rest) in [
            ("#0 3 * * * $HOME/.local/bin/backup", ""),
            ("30 4 * * * $HOME/.local/bin/backup", "2 2 * * * last\n"),
            ("0 3 * * * /home/ada/.local/bin/backup", ""),
            ("0 3 * * * \"${HOME}/.local/bin/backup\" -v", ""),
            ("", OF_THE_TEAM),
            ("", "2 2 * * * last\n"),
            ("", ""),
        ] {
            let table = match line {
                "" => format!("{mark}\n{rest}"),
                _ => format!("{mark}\n{line}\n{rest}"),
            };
            let changed = changed(&table, &[backup("0 3 * * *")]);
            let edited = EditedEntry {
                namespace: "private".to_string(),
                name: "backup".to_string(),
                line: line.to_string(),
            };

            assert_eq!(changed.text, format!("{BACKUP}{rest}"));
            assert_eq!(changed.edited, [edited]);
        }
    }

    #[test]
    fn an_edited_line_that_the_source_now_wants_too_is_no_conflict() {
        let (mark, _) = BACKUP.split_once('\n').unwrap();
        let moved = backup("30 4 * * *");

        for (table, wanted, after) in [
            (
                format!("{mark}\n{}\n", moved.line),
                vec![moved.clone()],
                moved.text(),
            ),
            (format!("{mark}\ndate\n"), vec![], "date\n".to_string()),
        ] {
            let changed = changed(&table, &wanted);

            assert_eq!(changed.text, after);
            assert_eq!(changed.edited, []);
        }
    }

    #[test]
    fn a_copied_entry_is_written_only_once() {
        let changed = changed(&format!("{BACKUP}{BACKUP}"), &[backup("0 3 * * *")]);

        assert_eq!(changed.text, BACKUP);
    }

    #[test]
    fn a_broken_mark_is_refused_with_its_line() {
        let table = "MAILTO=ada\n# Managed by vib. CronJob: private\n0 3 * * * backup\n";
        let refused = changed_table(table, &[], |_| true).err();

        assert_eq!(refused.map(|line| line.number), Some(2));
    }
}
