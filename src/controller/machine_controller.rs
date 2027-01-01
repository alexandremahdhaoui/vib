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

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;

use super::resource_controller::{
    asked, chosen, cloned_directory_of, is_a_resource_file, mistakes_in_one_line,
    path_in_home_directory, refuse_an_invalid_namespace, sentence, text_of as text_of_code,
    with_every_cause, DescribedResource, ShellCode, Store, DIRECTORY_OF_SCRIPTS,
};
use crate::controller::{ControllerError, MachineControllerImpl, MachineMethods, MachinePorts};
use crate::port::failure::Cause;
use crate::types::choices::Choices;
use crate::types::described_name::DescribedName;
use crate::types::file_set::FileSet;
use crate::types::found_secret::FoundSecret;
use crate::types::input_file::InputFile;
use crate::types::installation::Installation;
use crate::types::machine_config::MachineConfig;
use crate::types::machine_ports::MachineChanges;
use crate::types::new_resources::NewResources;
use crate::types::repository::Repository;
use crate::types::resource::Resource;
use crate::types::restored_commit::RestoredCommit;
use crate::types::run::{
    BuiltCommit, CommitContent, CommittedFile, Fetched, FileContent, GitBuildCommit, GitBuildMerge,
    GitClone, GitFetch, GitMoveBranch, GitPush, GitReadBranch, GitReadSkippedFiles,
    GitVerifyCommit, NamedFile, ReadFile, ReadFiles, ReadProgramOutput, ReadTypedDocuments,
    RemoveFile, RemoveOtherManagedFiles, RunProgram, UnsignedCommit, Variable, Verified,
    WriteCronTable, WriteFile, WriteManagedFile,
};
use crate::types::script_set::ScriptSet;
use crate::types::searched_commits::SearchedCommits;
use crate::types::searched_part::SearchedPart;
use crate::types::text::Text;
use crate::types::unsearched_reason::UnsearchedReason;
use crate::util::addresses::{has_a_user_or_a_password, without_a_secret_path};
use crate::util::applied_resources::{applied_resources, AppliedResource};
use crate::util::bash_mistakes::{
    mistakes_printed_by, ADVICE_FOR_EXTGLOB, FIRST_MISTAKE_OF_ALL_CODES_TOGETHER,
    FIRST_MISTAKE_OF_EACH_CODE, WITHOUT_EXTGLOB, WITH_EXTGLOB,
};
use crate::util::cloned_directory::{
    do_overlap, is_without_a_commit, number_of_commits, ClonedDirectory, ClonedKind, StateOfClone,
};
use crate::util::config_text::{
    entries_in, mistakes_in_config, with_entry, with_skipped_signatures, Entry,
};
use crate::util::cron_table::{changed_table, has_an_entry, ChangedTable, CronEntry, EditedEntry};
use crate::util::generated_shell_code::{content_of, loader_of, path_of, source_of, LOADER};
use crate::util::git_settings::has_a_signing_key;
use crate::util::installed_file::{
    installed_file, installed_script, InstalledFile, Origin, SourceFile,
};
use crate::util::near_word::suggestion;
use crate::util::resource_mistakes::{sets_with_files_in, unknown_names};
use crate::util::resource_text::{read, ResourceText};
use crate::util::shell_block::{has_no_block, with_block, without_block, Edit, MissingMark};
use crate::util::shell_text::argument;
use crate::util::written_resource::{readable, resources_written_in, WrittenResource, KINDS};

const ALLOWED_SIGNERS: &str = ".config/vib/allowed_signers";

const CHECKED_OUT: &str = "HEAD";

pub(super) const CONFIG_FILE: &str = ".config/vib/config.yaml";

const KINDS_OF_DESCRIBE: &str =
    "cronjob, docset, expressionset, fileset, forgeworkspace, profile, repository, resolver or scriptset";

const PRINT_MISSING_PATHS: &str = r#"for path; do
  [ -e "$HOME/$path" ] || [ -L "$HOME/$path" ] || printf '%s\n' "$path"
done"#;

const LETTERS_OF_A_SHORT_HASH: usize = 12;

const MESSAGE_OF_LOCAL_CHANGES: &str = "Local changes";

const MOST_PLACES_IN_A_MESSAGE: usize = 10;

const PROGRAM: &str = ".local/bin/vib";

const REASON_IN_THE_REFLOG: &str = "vib sync";

pub(super) const RESOURCES: &str = "resources";

const COMMON_SHELL_FILES: [&str; 3] = [".bash_profile", ".bashrc", ".zshrc"];

const FILE_WITHOUT_KEYS: &str = "/dev/null";

const FIRST_SYSTEM_COMMAND: &str = r#"for name; do
  if command -v "$name" > /dev/null; then
    echo "$name"
    exit 0
  fi
done
exit 3"#;

const ADD_AN_ALLOWED_SIGNER: &str = r#"mkdir -p ~/.config/vib && echo "you@example.com $(cat ~/.ssh/id_ed25519.pub)" >> ~/.config/vib/allowed_signers"#;

const SET_THE_SIGNING_KEY: &str =
    "git config --global gpg.format ssh && git config --global user.signingKey ~/.ssh/id_ed25519.pub";

const SETTINGS_OF_SIGNATURES: [&str; 5] = [
    "config",
    "--global",
    "--includes",
    "--get-regexp",
    r"^(gpg\.format|user\.signingkey|gpg\.ssh\.defaultkeycommand)$",
];

const IGNORED_BY_GIT: &str = "git ignores this file, so vib does not install it";

const IN_ANOTHER_REPOSITORY: &str =
    "this file belongs to another git repository, so vib does not install it";

const NO_SYSTEM_COMMAND: i32 = 3;

const SYSTEM_DIRECTORIES: &str = "/usr/bin:/bin:/usr/sbin:/sbin";

const UP_TO_DATE: &str = "up to date";

const MODE_OF_EXECUTABLE_FILES: u32 = 0o755;

const MODE_OF_NEW_FILES: u32 = 0o644;

const OWNER_MAY_WRITE: u32 = 0o200;

const MODE_OF_SHELL_CODE: u32 = 0o444;

const OWNER_OF_SHELL_CODE: &str = "the shell code of all repositories";

impl MachineMethods for MachineControllerImpl {
    fn restore(
        &self,
        ports: &MachinePorts,
        input: RestoredCommit,
        changes: &mut MachineChanges,
    ) -> Result<(), ControllerError> {
        let namespace = chosen(
            &input.namespace,
            &input.default_namespace,
            &input.repositories,
        )?;

        if input.commit.is_empty() {
            return Err(ControllerError::missing_commit(namespace));
        }

        let is_own = |repository: &&Repository| repository.namespace == namespace;
        let Some(repository) = input.repositories.iter().find(is_own) else {
            return Err(ControllerError::no_repositories());
        };

        if repository.address.is_none() {
            return Err(ControllerError::restore_without_address(namespace));
        }

        let sign = !input.insecure_skip_signature_verify;
        let allowed_signers = allowed_signers_of(ports, !sign, std::iter::once(repository))?;
        let newest = newest_trusted_commit(ports, repository, allowed_signers.as_deref())?;
        let own = local_changes(ports, repository, sign)?;
        refuse_a_secret_in_the_local_changes(ports, namespace, &own)?;

        let old_commit = GitBuildCommit {
            path: namespace.to_string(),
            parent: own.commit.clone(),
            content: CommitContent::OldCommit {
                commit: input.commit.clone(),
                paths: input.paths.clone(),
            },
            message: format!("Restore {}", input.commit),
            sign,
        };
        let restored = ports
            .reads
            .git_build_commit_in_data_dir(old_commit)
            .map_err(during(repository))?;
        refuse_a_secret_in_the_old_content(ports, &input, namespace, &own, &restored)?;

        let git = FilesOfGit::Committed(restored.files.keys().cloned().collect());
        let selected = Selected {
            command: "vib restore",
            namespace,
            required: Some(namespace),
            default_namespace: &input.default_namespace,
            repositories: &input.repositories,
            is_forced: input.force,
        };
        let (parts, left_out) = selected.parts(changes, |other| {
            if is_own(&other) {
                let part = Part::read(ports, other, Source::Commit(&restored), &git);

                part.map(|part| part.with_newest(newest.clone()))
                    .map_err(|error| {
                        let mistake = mistakes_in_one_line(&error);

                        ControllerError::mistake_in_old_commit(&input.commit, mistake)
                    })
            } else {
                Part::of_the_directory(ports, other)
            }
        })?;

        changes.git_move_branch_in_data_dir(GitMoveBranch {
            path: namespace.to_string(),
            from: own.commit.clone(),
            to: restored.commit.clone(),
            message: selected.command.to_string(),
        });

        install(ports, &selected, &parts, &left_out, changes)?;
        announce_missing_clones(ports, &selected, &parts, changes)
    }

    fn apply(
        &self,
        ports: &MachinePorts,
        input: NewResources,
        changes: &mut MachineChanges,
    ) -> Result<(), ControllerError> {
        let namespace = chosen(
            &input.namespace,
            &input.default_namespace,
            &input.repositories,
        )?;
        let is_own = |repository: &&Repository| repository.namespace == namespace;
        let Some(repository) = input.repositories.iter().find(is_own) else {
            return Err(ControllerError::no_repositories());
        };
        refuse_a_missing_repository(ports, repository)?;

        let applied = applied_files(ports, repository, &input.filename)?;
        let store = store_of(ports, repository, Source::Applied(&applied))?;
        write_applied_files(repository, &applied, changes);

        let Ok((_, profile)) = store.profile(&repository.profile) else {
            changes.announce(format!(
                "info: {namespace} has no profile \"{}\", so vib installs no file",
                repository.profile
            ));

            return Ok(());
        };
        let is_used = |name: &str| profile.spec.refs.iter().any(|set| set.name == name);
        let mut directories = Vec::new();
        let mut may_change_shell_code = false;

        for AppliedFile { resource, .. } in &applied {
            let name = &resource.name;

            match (resource.kind.as_str(), resource.directory_of_files()) {
                ("cronjob", _) if !is_used(name) => {
                    changes.announce(format!(
                        "info: the profile {} does not use {name}, so vib does not install this cron job",
                        repository.profile
                    ));
                }
                ("expressionset" | "fileset" | "scriptset", _) if !is_used(name) => {
                    changes.announce(format!(
                        "info: the profile {} does not use {name}, so vib installs no file of it",
                        repository.profile
                    ));
                }
                ("expressionset" | "resolver", _) => may_change_shell_code = true,
                (_, Some(directory)) => directories.push(format!("{namespace}/{directory}/")),
                (kind @ ("forgeworkspace" | "repository"), _) if !is_used(name) => {
                    changes.announce(format!(
                        "info: the profile {} does not use {name}, so vib does not clone this {}",
                        repository.profile,
                        readable(kind)
                    ));
                }
                (kind @ ("forgeworkspace" | "repository"), _) => {
                    changes.announce(format!(
                        "info: run vib sync to clone the {} {name}",
                        readable(kind)
                    ));
                }
                ("cronjob", _) if is_used(name) => {
                    changes.announce(format!("info: run vib sync to install the cron job {name}"));
                }
                ("profile", _) if *name == repository.profile => {
                    changes.announce("info: run vib sync to install the files of the profile");
                }
                _ => {}
            }
        }

        if directories.is_empty() && !may_change_shell_code {
            return Ok(());
        }

        let selected = Selected {
            command: "vib apply",
            namespace,
            required: Some(namespace),
            default_namespace: &input.default_namespace,
            repositories: &input.repositories,
            is_forced: input.force,
        };
        let allowed_signers = allowed_signers_of(
            ports,
            input.insecure_skip_signature_verify,
            std::iter::once(repository),
        )?;
        let (parts, left_out) = selected.parts(changes, |other| {
            if is_own(&other) {
                let signers = allowed_signers.as_deref();
                let (git, newest) = FilesOfGit::in_the_trusted_directory(ports, other, signers)?;
                let part = Part::read(ports, other, Source::Applied(&applied), &git)?;

                Ok(part.with_newest(newest))
            } else {
                Part::of_the_directory(ports, other)
            }
        })?;

        selected.leave_other_files(&left_out, |other| is_own(&other), changes);

        let own = parts.iter().filter(|part| is_own(&part.repository));

        for part in own.clone() {
            announce_a_first_installation(ports, part, changes);
        }

        for (_, file) in own.flat_map(|part| &part.files) {
            if directories
                .iter()
                .any(|directory| file.source.starts_with(directory))
            {
                changes.write_managed_file_in_home_dir(WriteManagedFile {
                    path: file.path.clone(),
                    mode: file.mode,
                    content: file.content.clone(),
                    owner: owner_of_files(repository),
                });
            }
        }

        if may_change_shell_code {
            write_shell_code(&selected, &parts, changes);
        }

        changes.force(input.force);

        Ok(())
    }

    fn describe(
        &self,
        ports: &MachinePorts,
        input: DescribedName,
    ) -> Result<Text, ControllerError> {
        let (kind, name) = if input.name.is_empty() {
            (String::new(), input.kind.as_str())
        } else {
            (input.kind.to_lowercase(), input.name.as_str())
        };

        if name.is_empty() {
            return Err(ControllerError::missing_name_to_describe());
        }

        if !kind.is_empty() && !KINDS.contains(&kind.as_str()) {
            return Err(ControllerError::unknown_kind(input.kind, KINDS_OF_DESCRIBE));
        }

        let repositories = asked(&input.namespace, &input.repositories)?;
        let is_a_path = kind.is_empty() && name.contains('/');
        let path = if is_a_path {
            let read = |request| ports.reads.read_output_of_shell_program(request);

            path_in_home_directory(read, name)?
        } else {
            None
        };
        let is_described = |file: &InstalledFile| {
            if is_a_path {
                path.as_ref() == Some(&file.path)
            } else {
                kind.is_empty() && file.is_called(name)
            }
        };
        let mut texts = Vec::new();
        let mut known = Vec::new();

        for repository in &repositories {
            let store = store_of(ports, repository, Source::Directory)?;

            let every_file = FilesOfGit::NoRepository;
            let sources = files_of(ports, repository, &store, Source::Directory, &every_file)?;
            let inner = &sources.inner_repositories;
            let files: Vec<InstalledFile> =
                sources.files.into_iter().map(|(_, file)| file).collect();

            for file in files.iter().filter(|file| is_described(file)) {
                let lines = lines_of_file(ports, repository, &store, inner, file)?;
                texts.push(aligned(&lines));
            }

            for resource in store.resources_called(&kind, name) {
                texts.push(text_of_resource(
                    ports, repository, &files, inner, resource,
                )?);
            }

            known.extend(store.names_of(&kind).into_iter().map(String::from));
        }

        if !texts.is_empty() {
            return Ok(Text {
                text: texts.join("\n\n"),
            });
        }

        if kind.is_empty() {
            return Err(ControllerError::nothing_to_describe(name));
        }

        let namespaces: Vec<&str> = repositories
            .iter()
            .map(|repository| repository.namespace.as_str())
            .collect();
        let suggestion = suggestion(name, known.iter().map(String::as_str));

        Err(ControllerError::resource_not_found(
            readable(&kind),
            name,
            namespaces.join("\" or \""),
            suggestion,
        ))
    }

    fn setup(
        &self,
        ports: &MachinePorts,
        input: Choices,
        changes: &mut MachineChanges,
    ) -> Result<(), ControllerError> {
        if input.local_only && !input.repository.is_empty() {
            return Err(ControllerError::local_repository_with_address());
        }

        let entry = chosen_entry(&input)?;

        refuse_an_invalid_namespace(std::slice::from_ref(&entry))?;
        refuse_an_unsafe_address(&input.repository)?;
        change_config(ports, &input, &entry, changes)?;
        refuse_a_missing_repository(ports, &entry)?;

        let mut repositories = input.repositories;
        let present = repositories
            .iter()
            .position(|repository| repository.namespace == entry.namespace);

        match present {
            Some(position) => repositories[position] = entry.clone(),
            None => repositories.push(entry.clone()),
        }

        let default_namespace = first_text(&input.default_namespace, &repositories[0].namespace);
        let selected = Selected {
            command: "vib setup",
            namespace: "",
            required: Some(&entry.namespace),
            default_namespace: &default_namespace,
            repositories: &repositories,
            is_forced: input.force,
        };
        selected.refuse_wrong_names(changes)?;

        let uses_git = repositories
            .iter()
            .any(|repository| repository.address.is_some());
        let is_verified = uses_git && !input.insecure_skip_signature_verify;

        if is_verified {
            refuse_missing_keys(ports, selected.is_forced, changes)?;
        }

        let signers = if has_a_list_of_keys(ports) {
            ALLOWED_SIGNERS
        } else {
            FILE_WITHOUT_KEYS
        };
        let signers = is_verified.then_some(signers);

        let (parts, left_out) = selected.parts(changes, |repository| {
            let (git, newest) = FilesOfGit::in_the_trusted_directory(ports, repository, signers)?;
            let part = Part::read(ports, repository, Source::Directory, &git)?;

            Ok(part.with_newest(newest))
        })?;

        install(ports, &selected, &parts, &left_out, changes)?;
        announce_missing_clones(ports, &selected, &parts, changes)
    }

    fn sync(
        &self,
        ports: &MachinePorts,
        input: MachineConfig,
        changes: &mut MachineChanges,
    ) -> Result<(), ControllerError> {
        let selected = Selected {
            command: "vib sync",
            namespace: &input.namespace,
            required: None,
            default_namespace: &input.default_namespace,
            repositories: &input.repositories,
            is_forced: input.force,
        };
        selected.refuse_wrong_names(changes)?;

        let uses_git = |repository: &Repository| {
            repository.address.is_some() && selected.is_synced(&repository.namespace)
        };
        let allowed_signers = allowed_signers_of(
            ports,
            input.insecure_skip_signature_verify,
            input
                .repositories
                .iter()
                .filter(|repository| uses_git(repository)),
        )?;

        let (parts, left_out) =
            selected.parts(changes, |repository| match &repository.address {
                Some(address) if uses_git(repository) => {
                    let shared = Shared {
                        repository,
                        address,
                        allowed_signers: allowed_signers.clone(),
                    };

                    Part::of_the_merge(ports, shared.merged(ports)?)
                }
                _ => Part::of_the_directory(ports, repository),
            })?;

        for merged in parts.iter().filter_map(|part| part.merged.as_ref()) {
            changes.git_move_branch_in_data_dir(GitMoveBranch {
                path: merged.repository.namespace.clone(),
                from: merged.own.commit.clone(),
                to: merged.commit().commit.clone(),
                message: REASON_IN_THE_REFLOG.to_string(),
            });
        }

        install(ports, &selected, &parts, &left_out, changes)?;

        let (missing, existing) = missing_and_existing_clones(ports, &selected, &parts)?;
        let moves = moves_of_clones(ports, &existing, changes)?;
        let (workspaces, repositories): (Vec<&ClonedDirectory>, Vec<&ClonedDirectory>) = missing
            .into_iter()
            .filter(|clone| is_ready_to_clone(ports, clone, changes))
            .partition(|clone| clone.kind == ClonedKind::ForgeWorkspace);

        for clone in repositories {
            let (title, address) = (clone.title(), &clone.address);

            changes.announce(format!("info: clone {title} from {address}"));
            changes.git_clone_in_home_dir(GitClone {
                address: address.clone(),
                path: clone.path.clone(),
            });
        }

        for part in &parts {
            if let Some(merged) = &part.merged {
                merged.push(part.is_pushed, changes);
            }
        }

        for request in moves {
            changes.run_program_git_program(request);
        }

        start_forge_for_each(ports, &workspaces, changes)
    }

    fn uninstall(
        &self,
        ports: &MachinePorts,
        input: Installation,
        changes: &mut MachineChanges,
    ) -> Result<(), ControllerError> {
        let is_other = |repository: &Repository| repository.namespace != input.namespace;

        if !input.namespace.is_empty() && input.repositories.iter().any(is_other) {
            return Err(ControllerError::namespace_to_uninstall(&input.namespace));
        }

        let namespace = &input.default_namespace;
        let shell_file = shell_file_of(ports, namespace, &input.repositories).unwrap_or_else(|_| {
            changes.announce(format!(
                "info: vib cannot read the profile of {namespace}, so it looks for its block only in {}",
                COMMON_SHELL_FILES.map(|path| format!("~/{path}")).join(", ")
            ));

            None
        });
        let shell_files: BTreeSet<&str> = COMMON_SHELL_FILES
            .into_iter()
            .chain(shell_file.as_deref())
            .collect();

        change_shell_files(ports, None, shell_files.into_iter(), changes)?;

        let namespaces = input
            .repositories
            .iter()
            .map(|repository| repository.namespace.as_str())
            .collect();
        let known = ports.reads.read_cron_table_with_crontab_program();
        let is_unreadable = |error: &&Cause| !is_a_missing_program(error);

        if let Some(error) = known.as_ref().err().filter(is_unreadable) {
            changes.announce(format!(
                "info: cannot remove cron jobs, {}. If your cron table contains cron jobs of vib, remove them with crontab -e",
                mistakes_in_one_line(error)
            ));
        }

        change_cron_table(known, &[], &namespaces, input.force, changes)?;

        changes.force(input.force);
        changes.remove_other_managed_files_in_home_dir(RemoveOtherManagedFiles {
            keep: Vec::new(),
            owners: input
                .repositories
                .iter()
                .map(owner_of_files)
                .chain([OWNER_OF_SHELL_CODE.to_string()])
                .collect(),
        });

        for path in [ALLOWED_SIGNERS, PROGRAM, CONFIG_FILE] {
            match read_home_file(ports, path)? {
                Some(known) => changes.remove_file_in_home_dir(RemoveFile {
                    path: path.to_string(),
                    known: Some(known),
                }),
                None if path == PROGRAM => changes
                    .announce("info: the vib program stays, because it is not in ~/.local/bin"),
                None => {}
            }
        }

        changes.announce("info: your repositories in ~/.local/share/vib stay");

        Ok(())
    }
}

fn shell_file_of(
    ports: &MachinePorts,
    namespace: &str,
    repositories: &[Repository],
) -> Result<Option<String>, ControllerError> {
    let is_own = |repository: &&Repository| repository.namespace == namespace;
    let Some(repository) = repositories.iter().find(is_own) else {
        return Ok(None);
    };
    let store = store_of(ports, repository, Source::Directory)?;
    let (_, profile) = store.profile(&repository.profile)?;

    Ok(profile.spec.shell_file.clone())
}

struct Selected<'a> {
    command: &'a str,
    namespace: &'a str,
    required: Option<&'a str>,
    default_namespace: &'a str,
    repositories: &'a [Repository],
    is_forced: bool,
}

type HintOfNamespace = BTreeMap<String, String>;

struct Broken<'a> {
    repository: &'a Repository,
    error: ControllerError,
}

impl<'a> Selected<'a> {
    fn refuse_wrong_names(&self, changes: &mut MachineChanges) -> Result<(), ControllerError> {
        if self.repositories.is_empty() {
            return Err(ControllerError::no_repositories());
        }

        refuse_an_invalid_namespace(self.repositories)?;

        if !self.default_namespace.is_empty() {
            chosen("", self.default_namespace, self.repositories)?;
        }

        if !self.namespace.is_empty() {
            chosen(self.namespace, "", self.repositories)?;
            changes.announce(format!("sync only {}", self.namespace));
        }

        Ok(())
    }

    fn is_synced(&self, namespace: &str) -> bool {
        self.namespace.is_empty() || self.namespace == namespace
    }

    fn parts(
        &self,
        changes: &mut MachineChanges,
        part_of: impl Fn(&'a Repository) -> Result<Part<'a>, ControllerError>,
    ) -> Result<(Vec<Part<'a>>, HintOfNamespace), ControllerError> {
        let mut parts = Vec::new();
        let mut broken = Vec::new();

        for repository in self.repositories {
            match part_of(repository) {
                Ok(part) => parts.push(part),
                Err(error) => broken.push(Broken { repository, error }),
            }
        }

        while let Some(Conflict { positions, text }) = conflict_in(&parts, self.default_namespace) {
            for position in positions.into_iter().rev() {
                broken.push(Broken {
                    repository: parts.remove(position).repository,
                    error: ControllerError::invalid_file(&text),
                });
            }
        }

        let left_out = self.refuse_or_leave_out(broken, &parts, changes)?;

        Ok((parts, left_out))
    }

    fn refuse_or_leave_out(
        &self,
        mut broken: Vec<Broken>,
        parts: &[Part],
        changes: &mut MachineChanges,
    ) -> Result<HintOfNamespace, ControllerError> {
        let is_required =
            |broken: &Broken| Some(broken.repository.namespace.as_str()) == self.required;
        broken.sort_by_key(|broken| !is_required(broken));

        let Some(first) = broken.first() else {
            return Ok(HintOfNamespace::new());
        };
        let is_useful = !is_required(first)
            && parts
                .iter()
                .any(|part| self.is_synced(&part.repository.namespace));

        if !is_useful {
            return Err(broken.remove(0).error);
        }

        if !self.is_forced && has_commands(&first.error) {
            return Err(broken.remove(0).error);
        }

        if !self.is_forced {
            return Err(ControllerError::broken_repository(
                &first.repository.namespace,
                sentence(mistakes_in_one_line(&first.error)),
                self.command,
            ));
        }

        let mut left_out = HintOfNamespace::new();

        for Broken { repository, error } in &broken {
            let namespace = &repository.namespace;
            let (mistake, hint) = if has_commands(error) {
                (
                    with_every_cause(error),
                    format!("Repair the mistake in {namespace} first"),
                )
            } else {
                let mistake = mistakes_in_one_line(error);
                let hint = format!("Repair the mistake in {namespace} first, {mistake}");

                (mistake, hint)
            };

            for line in format!("error: {mistake}").lines() {
                changes.announce(line);
            }

            changes.announce(format!(
                "error: {namespace} stays as it is until you repair this mistake"
            ));
            changes.fail_after(format!("{namespace} was left out"));
            left_out.insert(namespace.clone(), hint);
        }

        Ok(left_out)
    }

    fn leave_other_files(
        &self,
        left_out: &HintOfNamespace,
        is_changed: impl Fn(&Repository) -> bool,
        changes: &mut MachineChanges,
    ) {
        let others = self
            .repositories
            .iter()
            .filter(|repository| !is_changed(repository));

        for repository in others {
            let hint = left_out.get(&repository.namespace).map(String::as_str);

            changes.leave_files_of(
                owner_of_files(repository),
                hint.unwrap_or(
                    "Run vib sync without --namespace and VIB_NAMESPACE to move the file",
                ),
            );
        }
    }
}

struct Part<'a> {
    repository: &'a Repository,
    newest: Option<String>,
    merged: Option<Merged<'a>>,
    shell_file: Option<String>,
    is_pushed: bool,
    files: Vec<(String, InstalledFile)>,
    clones: Vec<ClonedDirectory>,
    cron_entries: Vec<CronEntry>,
    shell_code: Vec<ShellCode>,
    infos: Vec<String>,
}

impl<'a> Part<'a> {
    fn of_the_directory(
        ports: &MachinePorts,
        repository: &'a Repository,
    ) -> Result<Self, ControllerError> {
        let git = FilesOfGit::in_the_directory(ports, repository)?;

        Self::read(ports, repository, Source::Directory, &git)
    }

    fn of_the_merge(ports: &MachinePorts, merged: Merged<'a>) -> Result<Self, ControllerError> {
        let repository = merged.repository;
        let git = FilesOfGit::Committed(merged.own.files.keys().cloned().collect());
        let part_of = |commit| Self::read(ports, repository, Source::Commit(commit), &git);
        let part = part_of(merged.commit()).map_err(|error| {
            if merged.with_server.is_some() && part_of(&merged.own).is_ok() {
                ControllerError::mistake_of_another_machine(mistakes_in_one_line(&error))
            } else {
                error
            }
        });

        merged.refuse_a_secret(ports, part.as_ref().map_or(true, |part| part.is_pushed))?;

        let mut part = part?.with_newest(merged.newest.clone());
        part.merged = Some(merged);

        Ok(part)
    }

    fn with_newest(self, newest: Option<String>) -> Self {
        Self { newest, ..self }
    }

    fn read(
        ports: &MachinePorts,
        repository: &'a Repository,
        source: Source,
        git: &FilesOfGit,
    ) -> Result<Self, ControllerError> {
        let store = store_of(ports, repository, source)?;
        let (_, profile) = store.profile(&repository.profile)?;
        store.refuse_an_unknown_script()?;
        let found = files_of(ports, repository, &store, source, git)?;
        let sets = store.sets_of_profile(&repository.profile)?;

        if let Some(mistake) = found.mistakes.first() {
            return Err(ControllerError::invalid_file(mistake));
        }

        let part = Self {
            repository,
            newest: None,
            merged: None,
            shell_file: profile.spec.shell_file.clone(),
            is_pushed: profile.spec.push,
            infos: found.infos,
            files: found.files,
            clones: sets
                .iter()
                .filter_map(|set| cloned_directory_of(set))
                .collect(),
            cron_entries: sets
                .iter()
                .filter_map(|set| store.cron_entry_of(&set.document))
                .collect(),
            shell_code: store.shell_code_of_profile(&repository.profile)?,
        };
        refuse_invalid_shell_code(ports, repository, &part.shell_code)?;

        match conflict_in(std::slice::from_ref(&part), "") {
            Some(conflict) => Err(ControllerError::invalid_file(conflict.text)),
            None => Ok(part),
        }
    }
}

struct Conflict {
    positions: BTreeSet<usize>,
    text: String,
}

fn conflict_in(parts: &[Part], default_namespace: &str) -> Option<Conflict> {
    let files = parts.iter().enumerate().flat_map(|(position, part)| {
        let files = part.files.iter();

        files.map(move |(set, file)| (Some(position), set.clone(), file.path.clone()))
    });
    let with_code = |(_, part): &(usize, &Part)| !part.shell_code.is_empty();
    let shell_codes =
        parts
            .iter()
            .enumerate()
            .filter(with_code)
            .map(|(position, Part { repository, .. })| {
                let namespace = &repository.namespace;

                (Some(position), source_of(namespace), path_of(namespace))
            });
    let has_code = parts.iter().any(|part| !part.shell_code.is_empty());
    let loader = has_code.then(|| (None, format!("~/{CONFIG_FILE}"), LOADER.to_string()));
    let mut installed: BTreeMap<String, (Option<usize>, String)> = BTreeMap::new();

    for (one, set, path) in files.chain(shell_codes).chain(loader) {
        if let Some((other, earlier)) = installed.get(&path) {
            return Some(Conflict {
                positions: [one, *other].into_iter().flatten().collect(),
                text: format!("{set}: ~/{path} is already installed by {earlier}"),
            });
        }

        installed.insert(path, (one, set));
    }

    for (path, (one, set)) in &installed {
        for (end, _) in path.match_indices('/') {
            let parent = &path[..end];

            if let Some((other, earlier)) = installed.get(parent) {
                return Some(Conflict {
                    positions: [*one, *other].into_iter().flatten().collect(),
                    text: format!("{set}: cannot install ~/{path}, because {earlier} installs a file at ~/{parent}"),
                });
            }
        }
    }

    if let Some(conflict) = conflict_with_a_clone(parts, &installed) {
        return Some(conflict);
    }

    let other = parts
        .iter()
        .position(|part| part.repository.namespace == default_namespace)?;
    let shell_file = parts[other].shell_file.as_deref()?;
    let (one, set) = installed.get(shell_file)?;

    Some(Conflict {
        positions: [*one, Some(other)].into_iter().flatten().collect(),
        text: format!(
            "{set}: cannot install ~/{shell_file}, because the profile uses it as shellFile"
        ),
    })
}

fn conflict_with_a_clone(
    parts: &[Part],
    installed: &BTreeMap<String, (Option<usize>, String)>,
) -> Option<Conflict> {
    let files = installed
        .iter()
        .map(|(path, (position, set))| (*position, path.as_str(), set.as_str()));
    let shell_files = parts.iter().enumerate().filter_map(|(position, part)| {
        let path = part.shell_file.as_deref()?;

        Some((Some(position), path, "the profile, as its shellFile,"))
    });
    let mut used: Vec<(Option<usize>, &str, &str)> = files.chain(shell_files).collect();

    for (position, part) in parts.iter().enumerate() {
        for ClonedDirectory { source, path, .. } in &part.clones {
            if let Some((other, used, by)) = used.iter().find(|(_, used, _)| do_overlap(used, path))
            {
                return Some(Conflict {
                    positions: [Some(position), *other].into_iter().flatten().collect(),
                    text: format!(
                        "{source}: cannot clone into ~/{path}, because {by} uses ~/{used}"
                    ),
                });
            }

            used.push((Some(position), path, source));
        }
    }

    None
}

#[derive(Clone, Copy)]
enum Source<'a> {
    Applied(&'a [AppliedFile]),
    Commit(&'a BuiltCommit),
    Directory,
}

struct AppliedFile {
    resource: AppliedResource,
    path: String,
    known: Option<FileContent>,
}

fn applied_files(
    ports: &MachinePorts,
    repository: &Repository,
    input: &InputFile,
) -> Result<Vec<AppliedFile>, ControllerError> {
    let namespace = &repository.namespace;
    let typed_path = if is_a_resource_file(&input.path) {
        input.path.clone()
    } else {
        format!("{}.yaml", input.path)
    };
    let mistake = |error: &dyn Error| {
        let text = mistakes_in_one_line(error);
        let text = text.trim_start_matches("invalid resource files: ");
        let text = text.trim_start_matches("invalid file ");

        ControllerError::invalid_file(text.replace(&typed_path, &input.path))
    };
    let typed = ports
        .reads
        .read_typed_documents_of(vec![NamedFile {
            path: typed_path.clone(),
            mode: MODE_OF_NEW_FILES,
            content: input.content.clone(),
        }])
        .map_err(|cause| mistake(&cause))?;
    Store::of(namespace, typed).map_err(|error| mistake(&error))?;

    let text = String::from_utf8_lossy(&input.content);
    let resources = applied_resources(&text);
    let present = resource_files(ports, repository)?;
    let texts: Vec<(String, String)> = present
        .iter()
        .map(|file| {
            let text = String::from_utf8_lossy(&file.content);

            (file.path.clone(), text.into_owned())
        })
        .collect();
    let mut files = Vec::new();

    for resource in resources {
        let path = resource.path_among(&texts).map_err(|file| {
            ControllerError::resource_with_neighbors(
                readable(&resource.kind),
                &resource.name,
                format!("{namespace}/{RESOURCES}/{}", file.path),
            )
        })?;
        let known = present.iter().find(|file| file.path == path);

        files.push(AppliedFile {
            known: known.map(|file| FileContent {
                mode: file.mode,
                content: file.content.clone(),
            }),
            path,
            resource,
        });
    }

    let written = |(path, text): (&String, &str)| resources_written_in(path, &read(text).resources);
    let known: Vec<WrittenResource> = store_of(ports, repository, Source::Applied(&files))?
        .texts()
        .iter()
        .map(|(path, text)| (path, text.as_ref()))
        .flat_map(written)
        .collect();

    match unknown_names(&read(&text).resources, &known).first() {
        Some(unknown) => Err(ControllerError::invalid_file(format!(
            "{}:{}:{}: {}",
            input.path, unknown.line, unknown.column, unknown.message
        ))),
        None => Ok(files),
    }
}

fn resource_files(
    ports: &MachinePorts,
    repository: &Repository,
) -> Result<Vec<NamedFile>, ControllerError> {
    let files = ports.reads.read_files_in_data_dir(ReadFiles {
        path: format!("{}/{RESOURCES}", repository.namespace),
    });
    let mut files = files.map_err(during(repository))?.unwrap_or_default();
    files.retain(|file| is_a_resource_file(&file.path));

    Ok(files)
}

fn write_applied_files(
    repository: &Repository,
    files: &[AppliedFile],
    changes: &mut MachineChanges,
) {
    for AppliedFile {
        resource,
        path,
        known,
    } in files
    {
        let content = resource.text.clone().into_bytes();

        if known.as_ref().is_some_and(|known| known.content == content) {
            continue;
        }

        changes.write_file_in_data_dir(WriteFile {
            path: format!("{}/{RESOURCES}/{path}", repository.namespace),
            mode: known.as_ref().map_or(MODE_OF_NEW_FILES, |file| file.mode),
            content,
            known: known.clone(),
        });
    }
}

struct Shared<'a> {
    repository: &'a Repository,
    address: &'a str,
    allowed_signers: Option<String>,
}

struct Merged<'a> {
    repository: &'a Repository,
    address: &'a str,
    branch: String,
    newest: Option<String>,
    own: BuiltCommit,
    server_commit: Option<String>,
    with_server: Option<BuiltCommit>,
    unreachable: Option<String>,
}

impl<'a> Shared<'a> {
    fn merged(&self, ports: &MachinePorts) -> Result<Merged<'a>, ControllerError> {
        refuse_an_unsafe_address(self.address)?;
        refuse_a_missing_repository(ports, self.repository)?;

        let Self {
            repository,
            address,
            ..
        } = *self;
        let namespace = &repository.namespace;
        let path = || namespace.clone();
        let newest = newest_trusted_commit(ports, repository, self.allowed_signers.as_deref())?;
        let branch = ports
            .reads
            .git_read_branch_in_data_dir(GitReadBranch { path: path() })
            .map_err(during(repository))?;
        let own = local_changes(ports, repository, self.allowed_signers.is_some())?;
        let fetched = ports
            .reads
            .git_fetch_in_data_dir(GitFetch {
                path: path(),
                address: address.to_string(),
                branch: branch.clone(),
                allowed_signers: self.allowed_signers.clone(),
            })
            .map_err(during(repository))?;
        let (server_commit, unreachable) = match fetched {
            Fetched::Fetched { commit } => (Some(commit), None),
            Fetched::Empty => (None, None),
            Fetched::Unreachable { reason } => (None, Some(reason)),
            Fetched::NotSigned(commit) => return Err(untrusted_commit(namespace, &commit)),
            Fetched::Rewritten {
                server_commit: None,
                ..
            } => {
                return Err(ControllerError::missing_branch(namespace, branch));
            }
            Fetched::Rewritten {
                server_commit: Some(commit),
                own_commits,
            } => {
                return Err(ControllerError::rewritten_history(
                    namespace,
                    branch,
                    commit,
                    own_commits,
                    address_without_a_secret(repository),
                ));
            }
        };
        let with_server = match &server_commit {
            Some(theirs) => Some(self.merge(ports, &branch, &own.commit, theirs)?),
            None => None,
        };

        Ok(Merged {
            repository,
            address,
            branch,
            newest,
            own,
            server_commit,
            with_server,
            unreachable,
        })
    }

    fn merge(
        &self,
        ports: &MachinePorts,
        branch: &str,
        ours: &str,
        theirs: &str,
    ) -> Result<BuiltCommit, ControllerError> {
        let namespace = &self.repository.namespace;
        let address = without_a_secret_path(self.address).trim_end_matches('/');
        let address = address.strip_suffix(".git").unwrap_or(address);
        let merge = GitBuildMerge {
            path: namespace.clone(),
            ours: ours.to_string(),
            theirs: theirs.to_string(),
            message: format!("Merge branch '{branch}' of {address}"),
            sign: self.allowed_signers.is_some(),
        };

        ports
            .reads
            .git_build_merge_in_data_dir(merge)
            .map_err(|cause| ControllerError::merge_failed(namespace, cause.chain(), theirs))
    }
}

fn local_changes(
    ports: &MachinePorts,
    repository: &Repository,
    sign: bool,
) -> Result<BuiltCommit, ControllerError> {
    let commit = GitBuildCommit {
        path: repository.namespace.clone(),
        parent: CHECKED_OUT.to_string(),
        content: CommitContent::WorkingDirectory,
        message: MESSAGE_OF_LOCAL_CHANGES.to_string(),
        sign,
    };
    let built = ports.reads.git_build_commit_in_data_dir(commit);

    Ok(built.map_err(during(repository))?)
}

fn has_commands(error: &ControllerError) -> bool {
    let is_declared_with_commands = [
        "linkedAllowedSigners",
        "rewrittenHistory",
        "unknownKey",
        "untrustedCommit",
    ]
    .contains(&error.error_type());

    is_declared_with_commands || with_every_cause(error).contains("\n  git -C ")
}

fn allowed_signers_of<'a>(
    ports: &MachinePorts,
    is_insecure: bool,
    mut repositories: impl Iterator<Item = &'a Repository>,
) -> Result<Option<String>, ControllerError> {
    if is_insecure || repositories.all(|repository| repository.address.is_none()) {
        return Ok(None);
    }

    if has_a_list_of_keys(ports) {
        Ok(Some(ALLOWED_SIGNERS.to_string()))
    } else {
        Err(ControllerError::missing_allowed_signers())
    }
}

fn has_a_list_of_keys(ports: &MachinePorts) -> bool {
    let is_missing_and_not_only_unreadable =
        matches!(read_home_file(ports, ALLOWED_SIGNERS), Ok(None));

    !is_missing_and_not_only_unreadable
}

fn newest_trusted_commit(
    ports: &MachinePorts,
    repository: &Repository,
    allowed_signers: Option<&str>,
) -> Result<Option<String>, ControllerError> {
    let (Some(_), Some(signers)) = (&repository.address, allowed_signers) else {
        return Ok(None);
    };
    let verified = ports
        .reads
        .git_verify_commit_in_data_dir(GitVerifyCommit {
            path: repository.namespace.clone(),
            allowed_signers: signers.to_string(),
        })
        .map_err(during(repository))?;

    match verified {
        Verified::NoCommit => Ok(None),
        Verified::Signed { commit, date, key } => {
            Ok(Some(format!("{commit} from {date} with the key {key}")))
        }
        Verified::NotSigned(commit) => Err(untrusted_commit(&repository.namespace, &commit)),
        Verified::SignersInRepository {
            repository,
            link: Some(link),
        } => {
            let copy = argument(&format!("{link}.copy"));
            let link = argument(&link);

            Err(ControllerError::linked_allowed_signers(
                repository,
                format!("cp -RL {link} {copy} && unlink {link} && mv {copy} {link}"),
            ))
        }
        Verified::SignersInRepository {
            repository,
            link: None,
        } => Err(ControllerError::repository_with_allowed_signers(repository)),
    }
}

fn untrusted_commit(namespace: &str, untrusted: &UnsignedCommit) -> ControllerError {
    let UnsignedCommit {
        checked_commit,
        is_checked_out,
        trusted_commits,
        count,
        commit,
        date,
        key,
        reason,
    } = untrusted;
    let commit = format!("{} from {date}", short_hash(commit));
    let range = if trusted_commits.is_empty() {
        checked_commit.clone()
    } else {
        format!("{checked_commit} --not {}", trusted_commits.join(" "))
    };
    let (next_step, command) = if *is_checked_out {
        (
            "Trust these changes with this command",
            format!("commit --allow-empty --only -S -m \"Trust {checked_commit}\""),
        )
    } else {
        (
            "Bring these changes into your clone with this command. The command installs nothing, and the next vib sync asks again before it trusts the changes",
            format!("merge {checked_commit}"),
        )
    };
    let commits = if *count == 1 {
        "1 commit has".to_string()
    } else {
        format!("{count} commits have")
    };

    match key {
        Some(key) => {
            ControllerError::unknown_key(key, commit, namespace, reason, range, next_step, command)
        }
        None => ControllerError::untrusted_commit(
            commit, namespace, reason, commits, range, next_step, command,
        ),
    }
}

impl Merged<'_> {
    fn commit(&self) -> &BuiltCommit {
        self.with_server.as_ref().unwrap_or(&self.own)
    }

    fn refuse_a_secret(
        &self,
        ports: &MachinePorts,
        is_pushed: bool,
    ) -> Result<(), ControllerError> {
        let namespace = &self.repository.namespace;

        if !is_pushed || self.unreachable.is_some() {
            return refuse_a_secret_in_the_local_changes(ports, namespace, &self.own);
        }

        let known = self.server_commit.clone();
        let new_branch = known.is_none().then(|| self.branch.clone());
        let searched = ports
            .secrets
            .find(namespace, known, &self.commit().commit, new_branch)?;
        let is_the_branch = |secret: &&FoundSecret| secret.part == SearchedPart::Branch;

        if let Some(secret) = searched.secrets.iter().find(is_the_branch) {
            return Err(ControllerError::secret_in_the_branch(
                namespace,
                &secret.rule,
            ));
        }

        let (new, old): (Vec<&FoundSecret>, Vec<&FoundSecret>) = searched
            .secrets
            .iter()
            .partition(|secret| secret.commit == self.own.commit);

        if old.is_empty() && !new.is_empty() {
            refuse_a_secret_in_the_local_changes(ports, namespace, &self.own)?;
        }

        let in_a_commit = if old.is_empty() { new } else { old };

        if !in_a_commit.is_empty() {
            return Err(ControllerError::secret_in_old_commit(
                namespace,
                places_of(namespace, &in_a_commit),
            ));
        }

        refuse_an_unsearched_file(namespace, &searched)
    }

    fn push(&self, is_pushed: bool, changes: &mut MachineChanges) {
        let namespace = &self.repository.namespace;

        match (is_pushed, &self.unreachable) {
            (true, None) => changes.git_push_in_data_dir(GitPush {
                path: namespace.clone(),
                commit: self.commit().commit.clone(),
                address: self.address.to_string(),
                branch: self.branch.clone(),
            }),
            (false, None) => {}
            (is_pushed, Some(reason)) => {
                let reason = in_one_line(reason);

                changes.announce(format!("error: cannot fetch {namespace}: {reason}"));

                if is_pushed {
                    changes.announce(format!("error: {namespace} will not be pushed, run vib sync again when the network works"));
                }

                changes.fail_after(format!("{namespace} was not fetched"));
            }
        }
    }
}

fn refuse_a_secret_in_the_local_changes(
    ports: &MachinePorts,
    namespace: &str,
    own: &BuiltCommit,
) -> Result<(), ControllerError> {
    let known = Some(CHECKED_OUT.to_string());
    let searched = ports.secrets.find(namespace, known, &own.commit, None)?;

    if !searched.secrets.is_empty() {
        let secrets: Vec<&FoundSecret> = searched.secrets.iter().collect();

        return Err(ControllerError::secret_in_changes(
            namespace,
            places_of(namespace, &secrets),
        ));
    }

    refuse_an_unsearched_file(namespace, &searched)
}

fn refuse_a_secret_in_the_old_content(
    ports: &MachinePorts,
    input: &RestoredCommit,
    namespace: &str,
    own: &BuiltCommit,
    restored: &BuiltCommit,
) -> Result<(), ControllerError> {
    let known = Some(own.commit.clone());
    let searched = ports
        .secrets
        .find(namespace, known, &restored.commit, None)?;

    if !searched.secrets.is_empty() {
        let secrets: Vec<&FoundSecret> = searched.secrets.iter().collect();

        return Err(ControllerError::secret_in_restored_content(
            &input.commit,
            places_of(namespace, &secrets),
        ));
    }

    refuse_an_unsearched_file(namespace, &searched)
}

fn refuse_an_unsearched_file(
    namespace: &str,
    searched: &SearchedCommits,
) -> Result<(), ControllerError> {
    let Some(file) = searched.unsearched.first() else {
        return Ok(());
    };
    let path = format!("{namespace}/{}", file.path);
    let commit = short_hash(&file.commit);
    let unsearched =
        |reason| ControllerError::unsearched_file(&path, reason, &file.exception, namespace);

    Err(match file.reason {
        UnsearchedReason::Binary => unsearched("binary"),
        UnsearchedReason::GitLfs => ControllerError::file_in_git_lfs(&path, commit),
        UnsearchedReason::KeyStore => ControllerError::key_store(&path, commit),
        UnsearchedReason::TooLarge => unsearched("larger than 64 MB"),
    })
}

fn short_hash(commit: &str) -> String {
    commit.chars().take(LETTERS_OF_A_SHORT_HASH).collect()
}

fn places_of(namespace: &str, secrets: &[&FoundSecret]) -> String {
    let mut places: Vec<String> = secrets
        .iter()
        .take(MOST_PLACES_IN_A_MESSAGE)
        .map(|secret| {
            let FoundSecret {
                commit,
                part,
                path,
                line,
                rule,
            } = secret;
            let commit = short_hash(commit);
            let place = match part {
                SearchedPart::Author => "the author".to_string(),
                SearchedPart::Branch => "the branch name".to_string(),
                SearchedPart::Content => format!("{namespace}/{path}:{line}"),
                SearchedPart::Message => "the message".to_string(),
                SearchedPart::Name => format!("the file name {namespace}/{path}"),
            };

            format!("{place} in commit {commit} by the rule {rule}")
        })
        .collect();

    if secrets.len() > places.len() {
        places.push(format!("{} more", secrets.len() - places.len()));
    }

    places.join(" and ")
}

fn install(
    ports: &MachinePorts,
    selected: &Selected,
    parts: &[Part],
    left_out: &HintOfNamespace,
    changes: &mut MachineChanges,
) -> Result<(), ControllerError> {
    let default_namespace = selected.default_namespace;
    let has_a_shell_file = parts.iter().any(|part| part.shell_file.is_some());

    if has_a_shell_file && default_namespace.is_empty() {
        return Err(ControllerError::missing_default_namespace());
    }

    let is_synced = |part: &&Part| selected.is_synced(&part.repository.namespace);

    for part in parts.iter().filter(is_synced) {
        announce_a_first_installation(ports, part, changes);

        for info in &part.infos {
            changes.announce(info.clone());
        }

        for (_, file) in &part.files {
            changes.write_managed_file_in_home_dir(WriteManagedFile {
                path: file.path.clone(),
                mode: file.mode,
                content: file.content.clone(),
                owner: owner_of_files(part.repository),
            });
        }
    }

    let kept_shell_code = write_shell_code(selected, parts, changes);
    let installed: BTreeSet<String> = parts
        .iter()
        .flat_map(|part| part.files.iter().map(|(_, file)| file.path.clone()))
        .collect();
    let part_of_the_shell = parts
        .iter()
        .find(|part| part.repository.namespace == default_namespace);
    let shell_file = part_of_the_shell.and_then(|part| part.shell_file.as_deref());
    let every_shell_file_is_known =
        part_of_the_shell.is_some() || parts.len() == selected.repositories.len();

    if every_shell_file_is_known && selected.is_synced(default_namespace) {
        let others = COMMON_SHELL_FILES
            .into_iter()
            .filter(|path| Some(*path) != shell_file && !installed.contains(*path));

        change_shell_files(ports, shell_file, others, changes)?;
    } else if let Some(path) = shell_file {
        announce_a_missing_block(ports, path, changes);
    }

    let synced: Vec<String> = parts
        .iter()
        .filter(is_synced)
        .map(|part| owner_of_files(part.repository))
        .collect();
    let is_changed = |repository: &Repository| synced.contains(&owner_of_files(repository));
    let synced_parts = parts.iter().filter(is_synced);
    let entries: Vec<CronEntry> = synced_parts
        .clone()
        .flat_map(|part| part.cron_entries.iter().cloned())
        .collect();
    let namespaces: BTreeSet<&str> = synced_parts
        .map(|part| part.repository.namespace.as_str())
        .collect();

    let known = ports.reads.read_cron_table_with_crontab_program();
    change_cron_table(known, &entries, &namespaces, selected.is_forced, changes)?;

    changes.force(selected.is_forced);
    selected.leave_other_files(left_out, is_changed, changes);
    changes.remove_other_managed_files_in_home_dir(RemoveOtherManagedFiles {
        keep: installed.into_iter().chain(kept_shell_code).collect(),
        owners: synced
            .into_iter()
            .chain([OWNER_OF_SHELL_CODE.to_string()])
            .collect(),
    });

    Ok(())
}

fn missing_paths(ports: &MachinePorts, paths: Vec<String>) -> Result<Vec<String>, ControllerError> {
    if paths.is_empty() {
        return Ok(paths);
    }

    let program = ["-c", PRINT_MISSING_PATHS, "sh"].map(String::from);
    let output = ports
        .reads
        .read_output_of_shell_program(ReadProgramOutput {
            arguments: program.into_iter().chain(paths).collect(),
            environment: Vec::new(),
        })?;

    if output.exit_code != 0 {
        return Err(ControllerError::broken_shell());
    }

    let printed = String::from_utf8_lossy(&output.stdout);

    Ok(printed.lines().map(String::from).collect())
}

type Clones<'a> = Vec<&'a ClonedDirectory>;

fn missing_and_existing_clones<'a>(
    ports: &MachinePorts,
    selected: &Selected,
    parts: &'a [Part],
) -> Result<(Clones<'a>, Clones<'a>), ControllerError> {
    let clones: Vec<&ClonedDirectory> = parts
        .iter()
        .filter(|part| selected.is_synced(&part.repository.namespace))
        .flat_map(|part| &part.clones)
        .collect();
    let paths = clones.iter().map(|clone| clone.path.clone()).collect();
    let missing = missing_paths(ports, paths)?;
    let is_missing = |clone: &&ClonedDirectory| missing.contains(&clone.path);

    Ok(clones.into_iter().partition(is_missing))
}

fn moves_of_clones(
    ports: &MachinePorts,
    existing: &[&ClonedDirectory],
    changes: &mut MachineChanges,
) -> Result<Vec<RunProgram>, ControllerError> {
    let repositories: Vec<&ClonedDirectory> = existing
        .iter()
        .copied()
        .filter(|clone| clone.kind == ClonedKind::Repository)
        .collect();

    if repositories.is_empty() {
        return Ok(Vec::new());
    }

    let home = home_directory(ports)?;
    let mut moves = Vec::new();

    for clone in repositories {
        let title = clone.title();
        let git = GitOfClone {
            ports,
            home: &home,
            path: &clone.path,
        };

        if !git.is_clone_of(&clone.address) {
            changes.announce(format!(
                "info: {title} stays as it is, because its directory is not a clone of {}",
                clone.address
            ));
            continue;
        }

        let state = match git.next_step(&clone.address) {
            Ok(NextStep::Nothing) => continue,
            Ok(NextStep::Stay(reason)) => {
                changes.announce(format!("info: {title} stays as it is, because {reason}"));
                continue;
            }
            Ok(NextStep::Move(state)) => state,
            Err(reason) => {
                changes.announce(format!("error: cannot update {title}: {reason}"));
                changes.announce(format!(
                    "error: {title} stays as it is, run vib sync again later"
                ));
                changes.fail_after(format!("{title} was not updated"));
                continue;
            }
        };

        let commits = number_of_commits(state.new_commits);

        changes.announce(format!("info: update {title}, {commits}"));

        if git.has_submodules() {
            changes.announce(format!(
                "info: vib does not update the submodules of {title}, run this command after the update: git -C ~/{} submodule update",
                argument(&clone.path)
            ));
        }

        moves.push(RunProgram {
            arguments: [
                "-C",
                &format!("{home}/{}", clone.path),
                "merge",
                "--quiet",
                "--ff-only",
                "--no-overwrite-ignore",
                &state.newest,
            ]
            .map(String::from)
            .to_vec(),
            environment: Vec::new(),
        });
    }

    Ok(moves)
}

enum NextStep {
    Nothing,
    Stay(String),
    Move(StateOfClone),
}

struct GitOfClone<'a> {
    ports: &'a MachinePorts<'a>,
    home: &'a str,
    path: &'a str,
}

impl GitOfClone<'_> {
    fn is_clone_of(&self, address: &str) -> bool {
        self.answer(&["config", "--local", "--get", "remote.origin.url"])
            .is_ok_and(|found| found.trim_end_matches('\n') == address)
    }

    fn next_step(&self, address: &str) -> Result<NextStep, String> {
        let head = self.answer(&["ls-remote", "--quiet", "--symref", "--", address, "HEAD"])?;

        if head.is_empty() {
            return Ok(NextStep::Nothing);
        }

        let branch = head.lines().find_map(|line| {
            line.strip_prefix("ref: refs/heads/")?
                .strip_suffix("\tHEAD")
        });
        let Some(branch) = branch else {
            return Ok(NextStep::Stay(
                "its server has no default branch".to_string(),
            ));
        };

        self.fetch(address, branch)?;

        let Some(state) = self.state()?.filter(|state| state.new_commits > 0) else {
            return Ok(NextStep::Nothing);
        };

        if let Some(reason) = state.reason_to_stay() {
            return Ok(NextStep::Stay(reason));
        }

        if let Some(file) = self.ignored_file_in_the_way(&state)? {
            return Ok(NextStep::Stay(format!(
                "the new commits would overwrite its file {file:?}"
            )));
        }

        self.try_to_move(&state)?;

        Ok(NextStep::Move(state))
    }

    fn fetch(&self, address: &str, branch: &str) -> Result<(), String> {
        let fetched = self
            .ports
            .reads
            .git_fetch_in_home_dir(GitFetch {
                path: self.path.to_string(),
                address: address.to_string(),
                branch: branch.to_string(),
                allowed_signers: None,
            })
            .map_err(|error| mistakes_in_one_line(&error))?;
        let newest = match fetched {
            Fetched::Fetched { commit }
            | Fetched::Rewritten {
                server_commit: Some(commit),
                ..
            } => commit,
            Fetched::Unreachable { reason } => return Err(in_one_line(&reason)),
            Fetched::Empty | Fetched::NotSigned(_) | Fetched::Rewritten { .. } => {
                return Err(format!("the server has no branch {branch}"));
            }
        };
        let reference = format!("refs/remotes/origin/{branch}");

        self.answer(&["update-ref", &reference, &newest])?;
        self.answer(&["symbolic-ref", "refs/remotes/origin/HEAD", &reference])
            .map(drop)
    }

    fn state(&self) -> Result<Option<StateOfClone>, String> {
        let newest_and_branch = self.answer(&[
            "for-each-ref",
            "--format=%(objectname) %(symref:short)",
            "refs/remotes/origin/HEAD",
        ])?;

        if !newest_and_branch.contains(" origin/") {
            return Ok(None);
        }

        let status = self.answer(&[
            "--no-optional-locks",
            "status",
            "--porcelain=v2",
            "--branch",
        ])?;
        let commits = if is_without_a_commit(&status) {
            "refs/remotes/origin/HEAD"
        } else {
            "HEAD...refs/remotes/origin/HEAD"
        };
        let counts = self.answer(&["rev-list", "--left-right", "--count", commits])?;

        StateOfClone::read(&counts, &status, &newest_and_branch)
            .map(Some)
            .ok_or_else(|| "git gave an incomplete answer".to_string())
    }

    fn ignored_file_in_the_way(&self, state: &StateOfClone) -> Result<Option<String>, String> {
        if state.is_without_a_commit {
            return Ok(None);
        }

        let added = self.answer(&[
            "diff",
            "--name-only",
            "--no-renames",
            "--diff-filter=A",
            "-z",
            "HEAD",
            &state.newest,
        ])?;
        let added: Vec<&str> = added.split_terminator('\0').collect();
        let in_the_home_directory = |file: &&str| format!("{}/{file}", self.path);
        let paths = added.iter().map(in_the_home_directory).collect();
        let missing =
            missing_paths(self.ports, paths).map_err(|error| mistakes_in_one_line(&error))?;
        let missing: BTreeSet<&String> = missing.iter().collect();

        Ok(added
            .iter()
            .find(|file| !missing.contains(&in_the_home_directory(file)))
            .map(ToString::to_string))
    }

    fn try_to_move(&self, state: &StateOfClone) -> Result<(), String> {
        let mut words = vec!["read-tree", "--dry-run", "-m", "-u"];

        if !state.is_without_a_commit {
            words.push("HEAD");
        }

        words.push(&state.newest);

        self.answer(&words).map(drop)
    }

    fn has_submodules(&self) -> bool {
        self.answer(&["config", "--local", "--get-regexp", r"^submodule\..*\.url$"])
            .is_ok()
    }

    fn answer(&self, words: &[&str]) -> Result<String, String> {
        let directory = format!("{}/{}", self.home, self.path);
        let parent = match directory.rsplit_once('/') {
            Some((parent, _)) => parent.to_string(),
            None => String::new(),
        };
        let output = self
            .ports
            .reads
            .read_output_of_git_program(ReadProgramOutput {
                arguments: ["-C", &directory]
                    .iter()
                    .chain(words)
                    .map(ToString::to_string)
                    .collect(),
                environment: vec![Variable {
                    name: "GIT_CEILING_DIRECTORIES".to_string(),
                    value: parent,
                }],
            })
            .map_err(|error| mistakes_in_one_line(&error))?;

        if output.exit_code == 0 {
            Ok(String::from_utf8_lossy(&output.stdout).into_owned())
        } else {
            let message = String::from_utf8_lossy(&output.stderr);
            let (mistake, _advice) = message.split_once("\n\n").unwrap_or((&message, ""));

            Err(in_one_line(mistake))
        }
    }
}

fn state_of_the_clone(
    ports: &MachinePorts,
    clone: &ClonedDirectory,
) -> Result<String, ControllerError> {
    if !missing_paths(ports, vec![clone.path.clone()])?.is_empty() {
        return Ok("not cloned, run vib sync".to_string());
    }

    if clone.kind == ClonedKind::ForgeWorkspace {
        return Ok("cloned".to_string());
    }

    let home = home_directory(ports)?;
    let git = GitOfClone {
        ports,
        home: &home,
        path: &clone.path,
    };

    if !git.is_clone_of(&clone.address) {
        return Ok(format!(
            "not cloned, because the directory is not a clone of {}",
            clone.address
        ));
    }

    Ok(match git.state() {
        Ok(Some(state)) => state.text(),
        Ok(None) => "cloned".to_string(),
        Err(reason) => format!("cloned, cannot read its state: {reason}"),
    })
}

fn home_directory(ports: &MachinePorts) -> Result<String, ControllerError> {
    let output = ports
        .reads
        .read_output_of_shell_program(ReadProgramOutput {
            arguments: ["-c", "printf %s \"$HOME\""].map(String::from).to_vec(),
            environment: Vec::new(),
        })?;
    let home = String::from_utf8_lossy(&output.stdout).into_owned();

    if output.exit_code != 0 || home.is_empty() {
        return Err(ControllerError::broken_shell());
    }

    Ok(home)
}

fn announce_missing_clones(
    ports: &MachinePorts,
    selected: &Selected,
    parts: &[Part],
    changes: &mut MachineChanges,
) -> Result<(), ControllerError> {
    for clone in missing_and_existing_clones(ports, selected, parts)?.0 {
        let title = clone.title();

        changes.announce(format!("info: {title} is not cloned yet, run vib sync"));
    }

    Ok(())
}

fn is_ready_to_clone(
    ports: &MachinePorts,
    clone: &ClonedDirectory,
    changes: &mut MachineChanges,
) -> bool {
    let request = |words: &[&str]| ReadProgramOutput {
        arguments: words.iter().copied().map(String::from).collect(),
        environment: Vec::new(),
    };
    let found_forge = match clone.kind {
        ClonedKind::Repository => Ok(()),
        ClonedKind::ForgeWorkspace => ports
            .reads
            .read_output_of_forge_program(request(&["version"]))
            .map(drop),
    };
    let answer = found_forge.and_then(|()| {
        let question = ["ls-remote", "--quiet", "--", &clone.address, "HEAD"];

        ports.reads.read_output_of_git_program(request(&question))
    });
    let reason = match answer {
        Ok(output) if output.exit_code == 0 => return true,
        Ok(output) => in_one_line(&String::from_utf8_lossy(&output.stderr)),
        Err(error) => mistakes_in_one_line(&error),
    };
    let title = clone.title();

    changes.announce(format!("error: cannot clone {title}: {reason}"));
    changes.announce(format!(
        "error: {title} will not be cloned, run vib sync again later"
    ));
    changes.fail_after(format!("{title} was not cloned"));

    false
}

fn start_forge_for_each(
    ports: &MachinePorts,
    workspaces: &[&ClonedDirectory],
    changes: &mut MachineChanges,
) -> Result<(), ControllerError> {
    if workspaces.is_empty() {
        return Ok(());
    }

    let home = home_directory(ports)?;

    for ClonedDirectory { address, path, .. } in workspaces {
        changes.announce(format!(
            "info: if forge stops before its end, run this command again: forge clone {} ~/{}",
            argument(address),
            argument(path)
        ));
        changes.run_program_forge_program(RunProgram {
            arguments: vec![
                "clone".to_string(),
                address.clone(),
                format!("{home}/{path}"),
            ],
            environment: Vec::new(),
        });
    }

    Ok(())
}

fn is_a_missing_program(error: &Cause) -> bool {
    error.source().is_none()
}

fn change_cron_table(
    known: Result<Vec<u8>, Cause>,
    wanted: &[CronEntry],
    namespaces: &BTreeSet<&str>,
    is_forced: bool,
    changes: &mut MachineChanges,
) -> Result<(), ControllerError> {
    let known = match known {
        Err(_) if wanted.is_empty() => return Ok(()),
        known => known?,
    };

    if wanted.is_empty() && !has_an_entry(&known) {
        return Ok(());
    }

    let text = std::str::from_utf8(&known).map_err(|error| {
        let before = &known[..error.valid_up_to()];

        ControllerError::unreadable_cron_table(
            before.iter().filter(|byte| **byte == b'\n').count() + 1,
            "the line is not UTF-8",
        )
    })?;
    let ChangedTable { text, edited } =
        changed_table(text, wanted, |namespace| namespaces.contains(namespace)).map_err(
            |line| ControllerError::unreadable_cron_table(line.number, "expected the text of vib"),
        )?;

    for EditedEntry {
        namespace,
        name,
        line,
    } in edited
    {
        let change = |present: &str| match line.as_str() {
            "" => "its line is missing".to_string(),
            line => format!("{present}: {line}"),
        };

        if !is_forced {
            return Err(ControllerError::edited_cron_job(
                name,
                change("its line is now"),
                namespace,
            ));
        }

        let change = change("this line gets lost");
        changes.announce(format!("info: overwrite the cron job \"{name}\", {change}"));
    }

    changes.write_cron_table_with_crontab_program(WriteCronTable {
        table: text.into_bytes(),
        known,
    });

    Ok(())
}

fn announce_a_first_installation(ports: &MachinePorts, part: &Part, changes: &mut MachineChanges) {
    let Some(newest) = &part.newest else {
        return;
    };
    let namespace = &part.repository.namespace;
    let shell_code = (!part.shell_code.is_empty()).then(|| path_of(namespace));
    let files = part.files.iter().map(|(_, file)| file.path.clone());
    let paths: Vec<String> = files.chain(shell_code).collect();
    let is_missing = |path: &String| matches!(read_home_file(ports, path), Ok(None));

    if paths.is_empty() || !paths.iter().all(is_missing) {
        return;
    }

    let on_the_server = part
        .merged
        .as_ref()
        .and_then(|merged| merged.server_commit.as_ref())
        .filter(|commit| !newest.starts_with(commit.as_str()));
    let commits = match on_the_server {
        Some(commit) => format!(
            "The newest commit on the server is {commit}. Before the fetch, the newest commit in the clone was {newest}"
        ),
        None => format!("The newest commit in the clone is {newest}"),
    };

    changes.announce(format!(
        "info: vib installs from {namespace} for the first time. {commits}"
    ));
    changes.announce(
        "info: compare this commit with another machine, because a signature does not prove that a commit is the newest one",
    );
}

fn write_shell_code(
    selected: &Selected,
    parts: &[Part],
    changes: &mut MachineChanges,
) -> Vec<String> {
    let mut write = |path: String, text: String| {
        changes.write_managed_file_in_home_dir(WriteManagedFile {
            path,
            mode: MODE_OF_SHELL_CODE,
            content: text.into_bytes(),
            owner: OWNER_OF_SHELL_CODE.to_string(),
        });
    };
    let namespaces = || {
        let repositories = selected.repositories.iter();

        repositories.map(|repository| repository.namespace.as_str())
    };
    let synced: BTreeMap<&str, &Part> = parts
        .iter()
        .map(|part| (part.repository.namespace.as_str(), part))
        .filter(|(namespace, _)| selected.is_synced(namespace))
        .collect();
    let mut kept = Vec::new();

    for namespace in namespaces() {
        let Some(part) = synced.get(namespace) else {
            kept.extend([path_of(namespace), LOADER.to_string()]);
            continue;
        };

        if !part.shell_code.is_empty() {
            let code = text_of_code(&part.shell_code);

            write(path_of(namespace), content_of(namespace, &code));
            kept.push(path_of(namespace));
        }
    }

    if parts.iter().any(|part| !part.shell_code.is_empty()) {
        let config = format!("~/{CONFIG_FILE}");

        write(LOADER.to_string(), loader_of(&config, namespaces()));
        kept.push(LOADER.to_string());
    }

    kept
}

fn refuse_invalid_shell_code(
    ports: &MachinePorts,
    repository: &Repository,
    codes: &[ShellCode],
) -> Result<(), ControllerError> {
    let namespace = &repository.namespace;
    let turned_on = codes.iter().position(|code| code.turns_on_extglob);
    let (without, with) = codes.split_at(turned_on.map_or(codes.len(), |position| position + 1));

    refuse_invalid_codes(ports, namespace, WITHOUT_EXTGLOB, 0, without)?;
    refuse_invalid_codes(
        ports,
        namespace,
        WITH_EXTGLOB,
        text_of_code(without).lines().count(),
        with,
    )
}

fn refuse_invalid_codes(
    ports: &MachinePorts,
    namespace: &str,
    options: &str,
    earlier_lines: usize,
    codes: &[ShellCode],
) -> Result<(), ControllerError> {
    if codes.is_empty() {
        return Ok(());
    }

    let mistakes_in = |script: &str, options: &str, texts: Vec<String>, answers: usize| {
        let program = ["-c", script, "sh", options].map(String::from);
        let output = ports
            .reads
            .read_output_of_shell_program(ReadProgramOutput {
                arguments: program.into_iter().chain(texts).collect(),
                environment: Vec::new(),
            })?;
        let mistakes = mistakes_printed_by(&output.stdout);

        if output.exit_code == 0 && mistakes.len() == answers {
            Ok(mistakes)
        } else {
            Err(ControllerError::broken_shell())
        }
    };

    let empty_lines = vec![String::new(); earlier_lines];
    let texts = codes.iter().map(|code| code.text.clone());
    let all = empty_lines.into_iter().chain(texts).collect();
    let together = mistakes_in(FIRST_MISTAKE_OF_ALL_CODES_TOGETHER, options, all, 1)?;

    let Some(Some(reason)) = together.into_iter().next() else {
        return Ok(());
    };

    let each = codes.iter().map(|code| code.written.clone()).collect();
    let mistakes = mistakes_in(FIRST_MISTAKE_OF_EACH_CODE, options, each, codes.len())?;
    let first = codes
        .iter()
        .zip(mistakes)
        .find_map(|(code, reason)| Some((code, reason?)));

    let Some((code, reason)) = first else {
        return Err(ControllerError::invalid_file(format!(
            "{}: two entries do not work together, {reason}. Run vib render --namespace={namespace} to see this line",
            source_of(namespace)
        )));
    };

    let written = vec![code.written.clone()];
    let with_extglob = mistakes_in(FIRST_MISTAKE_OF_EACH_CODE, WITH_EXTGLOB, written, 1)?;
    let is_a_pattern = with_extglob == [None];
    let hint = if is_a_pattern { ADVICE_FOR_EXTGLOB } else { "" };

    Err(ControllerError::invalid_file(format!(
        "{}: {reason}{hint}",
        code.entry
    )))
}

enum FilesOfGit {
    NoRepository,
    Committed(BTreeSet<String>),
    Ignored(Vec<String>),
}

impl FilesOfGit {
    fn in_the_directory(
        ports: &MachinePorts,
        repository: &Repository,
    ) -> Result<Self, ControllerError> {
        if repository.address.is_none() {
            return Ok(Self::NoRepository);
        }

        let ignored = ports
            .reads
            .git_read_skipped_files_in_data_dir(GitReadSkippedFiles {
                path: repository.namespace.clone(),
            })
            .map_err(during(repository))?;

        Ok(ignored.map_or(Self::NoRepository, Self::Ignored))
    }

    fn in_the_trusted_directory(
        ports: &MachinePorts,
        repository: &Repository,
        allowed_signers: Option<&str>,
    ) -> Result<(Self, Option<String>), ControllerError> {
        let git = Self::in_the_directory(ports, repository)?;
        let newest = match git {
            Self::NoRepository => None,
            _ => newest_trusted_commit(ports, repository, allowed_signers)?,
        };

        Ok((git, newest))
    }

    fn leaves_out(&self, path: &str) -> bool {
        match self {
            Self::NoRepository => false,
            Self::Committed(files) => !files.contains(path),
            Self::Ignored(entries) => entries.iter().any(|entry| {
                path.strip_prefix(entry.as_str())
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
            }),
        }
    }
}

fn inner_repository(path: &str) -> Option<&str> {
    let is_complete_name = |(start, name): &(usize, &str)| {
        let rest = &path[start + name.len()..];

        rest.is_empty() || rest.starts_with('/')
    };
    let (end, _) = path.match_indices("/.git").find(is_complete_name)?;

    Some(&path[..end])
}

fn repository_around<'a>(
    inner_repositories: &'a BTreeSet<String>,
    path: &str,
) -> Option<&'a String> {
    inner_repositories
        .iter()
        .find(|inner| path.starts_with(&format!("{inner}/")))
}

fn text_of_resource(
    ports: &MachinePorts,
    repository: &Repository,
    files: &[InstalledFile],
    inner_repositories: &BTreeSet<String>,
    resource: DescribedResource,
) -> Result<String, ControllerError> {
    let mut lines = resource.lines;

    let has_no_state =
        resource.directory.is_none() && resource.cron_entry.is_none() && resource.clone.is_none();

    if has_no_state {
        return Ok(aligned(&lines));
    }

    let Repository {
        namespace, profile, ..
    } = repository;
    let is_used = resource.profiles.iter().any(|user| user == profile);

    if !is_used {
        let reason = if resource.profiles.is_empty() {
            "no profile uses this set".to_string()
        } else {
            format!("the profile \"{profile}\" does not use this set")
        };
        lines.push(("State", format!("not installed, because {reason}")));

        return Ok(aligned(&lines));
    }

    if let Some(entry) = &resource.cron_entry {
        lines.push(("State", state_of_the_cron_job(ports, entry)));
    }

    if let Some(clone) = &resource.clone {
        lines.push(("State", state_of_the_clone(ports, clone)?));
    }

    let Some(directory) = resource.directory else {
        return Ok(aligned(&lines));
    };

    let git = FilesOfGit::in_the_directory(ports, repository)?;
    let directory = format!("{namespace}/{directory}/");
    let rows: Vec<[String; 3]> = files
        .iter()
        .filter(|file| file.source.starts_with(&directory))
        .map(|file| {
            [
                file.source.clone(),
                format!("~/{}", file.path),
                state_of(ports, &git, inner_repositories, file),
            ]
        })
        .collect();
    let states: Vec<&str> = rows
        .iter()
        .map(|[_, _, state]| state.as_str())
        .filter(|state| ![IGNORED_BY_GIT, IN_ANOTHER_REPOSITORY].contains(state))
        .collect();
    let outdated = states.iter().filter(|state| **state != UP_TO_DATE).count();
    let state = match (outdated, states.len()) {
        (0, _) => UP_TO_DATE.to_string(),
        (1, 1) => "1 of 1 file is not up to date".to_string(),
        (1, all) => format!("1 of {all} files is not up to date"),
        (outdated, all) => format!("{outdated} of {all} files are not up to date"),
    };
    lines.push(("State", state));

    if rows.is_empty() {
        return Ok(aligned(&lines));
    }

    Ok(format!("{}\n\n{}", aligned(&lines), table_of(&rows)))
}

fn state_of_the_cron_job(ports: &MachinePorts, entry: &CronEntry) -> String {
    let table = match ports.reads.read_cron_table_with_crontab_program() {
        Ok(table) => String::from_utf8_lossy(&table).into_owned(),
        Err(error) => return with_every_cause(&error),
    };

    let state = if entry.is_up_to_date_in(&table) {
        UP_TO_DATE
    } else if entry.has_a_mark_in(&table) {
        "different from its source, run vib diff"
    } else {
        "not installed, run vib sync"
    };

    state.to_string()
}

fn table_of(rows: &[[String; 3]]) -> String {
    let head = ["FILE", "INSTALLED", "STATE"].map(String::from);
    let rows: Vec<&[String; 3]> = std::iter::once(&head).chain(rows).collect();
    let width = |column: usize| {
        let widths = rows.iter().map(|row| row[column].chars().count());

        widths.max().unwrap_or_default()
    };
    let (first, second) = (width(0), width(1));
    let lines: Vec<String> = rows
        .iter()
        .map(|[file, installed, state]| format!("{file:<first$}   {installed:<second$}   {state}"))
        .collect();

    lines.join("\n")
}

fn state_of(
    ports: &MachinePorts,
    git: &FilesOfGit,
    inner_repositories: &BTreeSet<String>,
    file: &InstalledFile,
) -> String {
    let is_left_out = file
        .source
        .split_once('/')
        .is_some_and(|(_, path)| git.leaves_out(path));
    let other_repository = repository_around(inner_repositories, &file.source);

    let state = match read_home_file(ports, &file.path) {
        _ if is_left_out && other_repository.is_some() => IN_ANOTHER_REPOSITORY,
        _ if is_left_out => IGNORED_BY_GIT,
        Err(error) => return with_every_cause(&error),
        Ok(None) => "not installed, run vib sync",
        Ok(Some(present)) if present.content == file.content && present.mode == file.mode => {
            UP_TO_DATE
        }
        Ok(Some(_)) if file.mode & OWNER_MAY_WRITE != 0 => "different from its source",
        Ok(Some(_)) => "different from its source, run vib diff",
    };

    state.to_string()
}

fn lines_of_file(
    ports: &MachinePorts,
    repository: &Repository,
    store: &Store,
    inner_repositories: &BTreeSet<String>,
    file: &InstalledFile,
) -> Result<Vec<(&'static str, String)>, ControllerError> {
    let parts: Vec<&str> = file.source.splitn(4, '/').collect();
    let (set, name) = (parts[2], parts[3]);
    let git = FilesOfGit::in_the_directory(ports, repository)?;
    let state = state_of(ports, &git, inner_repositories, file);
    let description = store.description_of(set, name);

    let mut lines = vec![
        ("Source", file.source.clone()),
        ("Installed", format!("~/{}", file.path)),
        ("Set", set.to_string()),
    ];
    lines.extend(description.map(|text| ("Description", text.to_string())));
    lines.push(("Profile", repository.profile.clone()));
    lines.push(("State", state));

    Ok(lines)
}

fn in_one_line(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();

    words.join(" ")
}

fn aligned(lines: &[(&str, String)]) -> String {
    let lines: Vec<String> = lines
        .iter()
        .map(|(label, value)| format!("{label:<13}{value}"))
        .collect();

    lines.join("\n")
}

pub(super) fn first_text(one: &str, other: &str) -> String {
    if one.is_empty() { other } else { one }.to_string()
}

fn chosen_entry(input: &Choices) -> Result<Repository, ControllerError> {
    let namespace = first_text(&input.namespace, &input.default_namespace);
    let present = input
        .repositories
        .iter()
        .find(|repository| repository.namespace == namespace);
    let (address, profile) = present.map_or(("", ""), |present| {
        (
            present.address.as_deref().unwrap_or_default(),
            present.profile.as_str(),
        )
    });
    let is_local = input.local_only || present.is_some_and(|present| present.address.is_none());
    let address = if input.local_only {
        String::new()
    } else {
        first_text(&input.repository, address)
    };
    let profile = first_text(&input.profile, profile);
    let missing: Vec<&str> = [
        ("--namespace", namespace.is_empty()),
        ("--repository", address.is_empty() && !is_local),
        ("--profile", profile.is_empty()),
    ]
    .into_iter()
    .filter(|(_, is_missing)| *is_missing)
    .map(|(flag, _)| flag)
    .collect();

    match missing.as_slice() {
        [] => Ok(Repository {
            address: (!address.is_empty()).then_some(address),
            namespace,
            profile,
        }),
        [flag] => Err(ControllerError::missing_flags(flag)),
        [before @ .., last] => Err(ControllerError::missing_flags(format!(
            "{} and {last}",
            before.join(", ")
        ))),
    }
}

fn source(file: &NamedFile) -> SourceFile<'_> {
    SourceFile {
        path: &file.path,
        mode: file.mode,
        content: &file.content,
    }
}

pub(super) fn refuse_an_unsafe_address(address: &str) -> Result<(), ControllerError> {
    let is_an_option_for_git = address.starts_with('-');

    if is_an_option_for_git {
        return Err(ControllerError::invalid_address());
    }

    if has_a_user_or_a_password(address) {
        return Err(ControllerError::user_in_address());
    }

    let is_only_a_word = !address.is_empty() && !address.contains(['/', ':']);

    if is_only_a_word {
        return Err(ControllerError::word_as_address());
    }

    Ok(())
}

fn address_without_a_secret(repository: &Repository) -> String {
    let address = repository.address.as_deref();
    let is_complete = |address: &&str| without_a_secret_path(address) == *address;

    argument(address.filter(is_complete).unwrap_or("ADDRESS"))
}

fn refuse_a_missing_repository(
    ports: &MachinePorts,
    entry: &Repository,
) -> Result<(), ControllerError> {
    let resources = ports.reads.read_files_in_data_dir(ReadFiles {
        path: format!("{}/resources", entry.namespace),
    });

    match (resources.map_err(during(entry))?, &entry.address) {
        (Some(_), _) => Ok(()),
        (None, Some(_)) => Err(ControllerError::missing_repository(
            &entry.namespace,
            address_without_a_secret(entry),
        )),
        (None, None) => Err(ControllerError::missing_local_repository(&entry.namespace)),
    }
}

fn change_config(
    ports: &MachinePorts,
    input: &Choices,
    entry: &Repository,
    changes: &mut MachineChanges,
) -> Result<(), ControllerError> {
    let known = read_home_file(ports, CONFIG_FILE)?;
    let text = known.as_ref().and_then(text_of).unwrap_or_default();
    let present: Vec<Entry> = input.repositories.iter().map(entry_of).collect();

    if entries_in(text) != Some(present) {
        return Err(ControllerError::another_config_file());
    }

    if let Some(mistake) = mistakes_in_config(text).first() {
        return Err(ControllerError::invalid_file(format!(
            "~/{CONFIG_FILE}:{}:{}: {}",
            mistake.line, mistake.column, mistake.message
        )));
    }

    let new = with_entry(text, &entry_of(entry))
        .and_then(|new| with_skipped_signatures(&new, input.insecure_skip_signature_verify))
        .ok_or_else(ControllerError::unknown_config_form)?;

    change_home_file(CONFIG_FILE, new, known, changes)
}

fn refuse_missing_keys(
    ports: &MachinePorts,
    is_forced: bool,
    changes: &mut MachineChanges,
) -> Result<(), ControllerError> {
    let mut commands = Vec::new();

    if !has_a_list_of_keys(ports) {
        commands.push(ADD_AN_ALLOWED_SIGNER);
    }

    let settings = ports.reads.read_output_of_git_program(ReadProgramOutput {
        arguments: SETTINGS_OF_SIGNATURES.map(String::from).to_vec(),
        environment: Vec::new(),
    })?;

    if !has_a_signing_key(&String::from_utf8_lossy(&settings.stdout)) {
        commands.push(SET_THE_SIGNING_KEY);
    }

    if commands.is_empty() {
        return Ok(());
    }

    let commands = commands.join(" && ");

    if !is_forced {
        return Err(ControllerError::missing_keys(commands));
    }

    changes.announce(format!(
        "error: cannot sign or verify commits yet. Set your SSH key with {commands}"
    ));
    changes.fail_after("vib sync needs your SSH key for signatures");

    Ok(())
}

fn entry_of(repository: &Repository) -> Entry {
    Entry {
        namespace: repository.namespace.clone(),
        address: repository.address.clone(),
        profile: repository.profile.clone(),
    }
}

fn owner_of_files(repository: &Repository) -> String {
    format!("repository \"{}\"", repository.namespace)
}

fn change_shell_files<'a>(
    ports: &MachinePorts,
    shell_file: Option<&str>,
    others: impl Iterator<Item = &'a str>,
    changes: &mut MachineChanges,
) -> Result<(), ControllerError> {
    for path in others {
        let unreadable_file_without_a_block = None;
        let known = read_home_file(ports, path).unwrap_or(unreadable_file_without_a_block);

        if let Some(text) = known.as_ref().and_then(text_of) {
            let new = without_block(text).map_err(|missing| missing_mark(path, &missing))?;

            announce_edits("remove", path, &new.edits, changes);
            change_home_file(path, new.text, known, changes)?;
        }
    }

    if let Some(path) = shell_file {
        let known = read_home_file(ports, path)?;
        let text = match &known {
            None => "",
            Some(file) => text_of(file).ok_or_else(|| {
                ControllerError::invalid_file(format!("~/{path}: the file is not UTF-8"))
            })?,
        };
        let new = with_block(text).map_err(|missing| missing_mark(path, &missing))?;

        announce_edits("overwrite", path, &new.edits, changes);
        change_home_file(path, new.text, known, changes)?;
    }

    Ok(())
}

fn announce_a_missing_block(ports: &MachinePorts, path: &str, changes: &mut MachineChanges) {
    let is_missing = match read_home_file(ports, path) {
        Ok(Some(file)) => text_of(&file).is_some_and(has_no_block),
        Ok(None) => true,
        Err(_) => false,
    };

    if is_missing {
        changes.announce(format!(
            "info: new shells load these files only after a complete vib sync, which adds the vib block to ~/{path}"
        ));
    }
}

fn read_home_file(
    ports: &MachinePorts,
    path: &str,
) -> Result<Option<FileContent>, ControllerError> {
    let path = path.to_string();

    Ok(ports.reads.read_file_in_home_dir(ReadFile { path })?)
}

pub(super) fn text_of(file: &FileContent) -> Option<&str> {
    std::str::from_utf8(&file.content).ok()
}

fn change_home_file(
    path: &str,
    new: String,
    known: Option<FileContent>,
    changes: &mut MachineChanges,
) -> Result<(), ControllerError> {
    let content = new.into_bytes();

    match &known {
        Some(file) if file.content == content => return Ok(()),
        Some(file) if file.mode & OWNER_MAY_WRITE == 0 => {
            return Err(ControllerError::invalid_file(format!(
                "~/{path}: the file is read-only, run chmod u+w ~/{path}"
            )));
        }
        _ => {}
    }

    changes.write_file_in_home_dir(WriteFile {
        path: path.to_string(),
        mode: known.as_ref().map_or(MODE_OF_NEW_FILES, |file| file.mode),
        content,
        known,
    });

    Ok(())
}

fn announce_edits(action: &str, path: &str, edits: &[Edit], changes: &mut MachineChanges) {
    for Edit { line, lost } in edits {
        match lost {
            Some(lost) => {
                changes.announce(format!("error: ~/{path}:{line}: this line was edited, but vib manages this block. To keep the line, move it outside of the block first"));
                changes.announce(format!("{action} the block of vib in ~/{path}, line {line} was edited and gets lost: {lost}"));
            }
            None => {
                changes.announce(format!(
                    "error: ~/{path}:{line}: this block was edited, but vib manages this block"
                ));
                changes.announce(format!("{action} the block of vib in ~/{path}"));
            }
        }
    }
}

pub(super) fn missing_mark(path: &str, missing: &MissingMark) -> ControllerError {
    let MissingMark { line, mark } = missing;

    ControllerError::invalid_file(format!("~/{path}:{line}: missing \"{mark}\", delete the other lines of the vib block and start the command again"))
}

fn during(repository: &Repository) -> impl Fn(Cause) -> Cause + '_ {
    |cause| {
        cause.during(format!(
            "reading the repository of namespace \"{}\"",
            repository.namespace
        ))
    }
}

fn store_of(
    ports: &MachinePorts,
    repository: &Repository,
    source: Source,
) -> Result<Store, ControllerError> {
    let namespace = &repository.namespace;
    let path = format!("{namespace}/{RESOURCES}");
    let documents = match source {
        Source::Directory => ports
            .reads
            .read_typed_documents_in_data_dir(ReadTypedDocuments { path }),
        Source::Applied(applied) => {
            let is_replaced = |file: &NamedFile| applied.iter().any(|new| new.path == file.path);
            let mut files = resource_files(ports, repository)?;
            files.retain(|file| !is_replaced(file));
            files.extend(applied.iter().map(|new| NamedFile {
                path: new.path.clone(),
                mode: MODE_OF_NEW_FILES,
                content: new.resource.text.clone().into_bytes(),
            }));

            for file in &mut files {
                file.path = format!("{path}/{}", file.path);
            }

            ports.reads.read_typed_documents_of(files)
        }
        Source::Commit(commit) => {
            let files = files_below(&commit.files, RESOURCES)
                .into_iter()
                .map(|file| NamedFile {
                    path: format!("{path}/{}", file.path),
                    ..file
                });

            ports.reads.read_typed_documents_of(files.collect())
        }
    };

    Store::of(namespace, documents.map_err(during(repository))?)
}

fn files_below(files: &BTreeMap<String, CommittedFile>, directory: &str) -> Vec<NamedFile> {
    files
        .iter()
        .filter_map(|(path, file)| {
            let path = path.strip_prefix(directory)?.strip_prefix('/')?;

            Some(NamedFile {
                path: path.to_string(),
                mode: if file.executable {
                    MODE_OF_EXECUTABLE_FILES
                } else {
                    MODE_OF_NEW_FILES
                },
                content: file.content.clone(),
            })
        })
        .collect()
}

struct FoundFiles {
    files: Vec<(String, InstalledFile)>,
    infos: Vec<String>,
    inner_repositories: BTreeSet<String>,
    mistakes: Vec<String>,
}

fn infos_about(
    left_out: &BTreeSet<String>,
    inner_repositories: &BTreeSet<String>,
    directory: &str,
    target: &str,
    rest: &str,
) -> BTreeSet<String> {
    let info_about = |path: &String| {
        let source = format!("{directory}/{path}");

        match repository_around(inner_repositories, &source) {
            Some(inner) => format!("info: {inner} is another git repository, so vib {rest}"),
            None => format!("info: git ignores {source}, so vib does not install ~/{target}{path}"),
        }
    };

    left_out.iter().map(info_about).collect()
}

fn files_of(
    ports: &MachinePorts,
    repository: &Repository,
    store: &Store,
    source: Source,
    git: &FilesOfGit,
) -> Result<FoundFiles, ControllerError> {
    let namespace = &repository.namespace;
    let is_shared = !matches!(git, FilesOfGit::NoRepository);
    let files_in = |directory: &str| -> Result<(Vec<NamedFile>, BTreeSet<String>), Cause> {
        let path = format!("{namespace}/{directory}");
        let present = ports.reads.read_files_in_data_dir(ReadFiles { path });
        let present = present.map_err(during(repository))?.unwrap_or_default();
        let (left_out, present): (Vec<NamedFile>, Vec<NamedFile>) =
            present.into_iter().partition(|file| {
                let path = format!("{directory}/{}", file.path);

                inner_repository(&path).is_some() || git.leaves_out(&path)
            });
        let files = match source {
            Source::Applied(_) | Source::Directory => present,
            Source::Commit(commit) => files_below(&commit.files, directory),
        };
        let mut left_out: BTreeSet<String> = left_out.into_iter().map(|file| file.path).collect();

        for file in &files {
            left_out.remove(&file.path);
        }

        Ok((files, left_out))
    };

    if is_shared {
        refuse_a_mistake_for_other_machines(store, namespace, &files_in)?;
    }

    let mut found = FoundFiles {
        files: Vec::new(),
        infos: Vec::new(),
        inner_repositories: BTreeSet::new(),
        mistakes: Vec::new(),
    };
    let rest_of_an_inner_repository = if is_shared {
        format!("installs only the files that {namespace} tracks")
    } else {
        "does not install its directory .git".to_string()
    };

    for document in store.sets_of_profile(&repository.profile)? {
        let (directory, left_out, target, installed) = match &document.document {
            Resource::FileSet(set) => {
                let directory = format!("files/{}", set.metadata.name);
                let (files, left_out) = files_in(&directory)?;
                let copies = copies_of(set, &format!("{namespace}/{directory}"), &files);

                (directory, left_out, "", copies)
            }
            Resource::ScriptSet(set) => {
                let directory = format!("scripts/{}", set.metadata.name);
                refuse_a_hidden_system_command(ports, set, &document.path)?;
                let (files, left_out) = files_in(&directory)?;
                let path = format!("{namespace}/{directory}");
                let scripts = scripts_of(set, &path, &files);
                let mistake = script_without_a_description(set, &path, &files);
                found
                    .mistakes
                    .extend(mistake.map(|mistake| format!("{}: {mistake}", document.path)));

                (directory, left_out, DIRECTORY_OF_SCRIPTS, scripts)
            }
            Resource::CronJob(_)
            | Resource::DocSet(_)
            | Resource::ExpressionSet(_)
            | Resource::Profile(_)
            | Resource::Repository(_)
            | Resource::Resolver(_)
            | Resource::ForgeWorkspace(_) => continue,
        };
        let installed = installed.map_err(|mistake| {
            ControllerError::invalid_file(format!("{}: {mistake}", document.path))
        })?;

        found.files.extend(
            installed
                .into_iter()
                .map(|file| (document.path.clone(), file)),
        );
        let directory = format!("{namespace}/{directory}");
        let inner = left_out.iter().filter_map(|path| {
            inner_repository(&format!("{directory}/{path}")).map(str::to_string)
        });
        found.inner_repositories.extend(inner);
        found.infos.extend(infos_about(
            &left_out,
            &found.inner_repositories,
            &directory,
            target,
            &rest_of_an_inner_repository,
        ));
    }

    Ok(found)
}

fn refuse_a_mistake_for_other_machines(
    store: &Store,
    namespace: &str,
    files_in: &impl Fn(&str) -> Result<(Vec<NamedFile>, BTreeSet<String>), Cause>,
) -> Result<(), ControllerError> {
    let texts: Vec<(&String, ResourceText)> = store
        .texts()
        .iter()
        .map(|(path, text)| (path, read(text)))
        .collect();
    let written: Vec<WrittenResource> = texts
        .iter()
        .flat_map(|(path, text)| resources_written_in(path, &text.resources))
        .collect();

    for (path, text) in &texts {
        let mut mistakes = unknown_names(&text.resources, &written);

        for mut set in sets_with_files_in(&text.resources) {
            let (files, ignored) = files_in(&set.directory)?;
            let committed: Vec<&str> = files.iter().map(|file| file.path.as_str()).collect();
            let every_file: Vec<&str> = committed
                .iter()
                .copied()
                .chain(ignored.iter().map(String::as_str))
                .collect();
            set.directory = format!("{namespace}/{}", set.directory);
            let not_from_git = set.mistakes(&every_file);

            mistakes.extend(set.mistakes(&committed).into_iter().map(|mut mistake| {
                if !not_from_git.contains(&mistake) {
                    mistake.message.push_str(", because git ignores it");
                }

                mistake
            }));
        }

        mistakes.sort_by_key(|mistake| (mistake.line, mistake.column));

        if let Some(mistake) = mistakes.first() {
            return Err(ControllerError::invalid_file(format!(
                "{path}:{}:{}: {}",
                mistake.line, mistake.column, mistake.message
            )));
        }
    }

    Ok(())
}

fn refuse_a_hidden_system_command(
    ports: &MachinePorts,
    set: &ScriptSet,
    path: &str,
) -> Result<(), ControllerError> {
    let names: Vec<String> = set
        .spec
        .scripts
        .iter()
        .filter(|script| script.replaces_system_command != Some(true))
        .map(|script| script.name.clone())
        .collect();

    if names.is_empty() {
        return Ok(());
    }

    let program = ["-c", FIRST_SYSTEM_COMMAND, "sh"].map(String::from);
    let output = ports
        .reads
        .read_output_of_shell_program(ReadProgramOutput {
            arguments: program.into_iter().chain(names).collect(),
            environment: vec![Variable {
                name: "PATH".to_string(),
                value: SYSTEM_DIRECTORIES.to_string(),
            }],
        })?;

    if output.exit_code == NO_SYSTEM_COMMAND {
        return Ok(());
    }

    let printed = String::from_utf8_lossy(&output.stdout);
    let hidden = printed.trim_end();

    if output.exit_code != 0 || hidden.is_empty() {
        return Err(ControllerError::broken_shell());
    }

    Err(ControllerError::invalid_file(format!("{path}: script \"{hidden}\" would hide the system command {hidden}, rename it or add replacesSystemCommand: true")))
}

fn script_without_a_description(
    set: &ScriptSet,
    directory: &str,
    files: &[NamedFile],
) -> Option<String> {
    let is_listed = |file: &&NamedFile| {
        set.spec
            .scripts
            .iter()
            .any(|script| script.name == file.path)
    };
    let file = &files.iter().find(|file| !is_listed(file))?.path;

    Some(format!("missing script \"{file}\", add its name and description or move {directory}/{file} to another directory"))
}

fn scripts_of(
    set: &ScriptSet,
    directory: &str,
    files: &[NamedFile],
) -> Result<Vec<InstalledFile>, String> {
    let scripts = set.spec.scripts.iter();
    let listed: BTreeSet<&str> = scripts.map(|script| script.name.as_str()).collect();
    let present: BTreeSet<&str> = files.iter().map(|file| file.path.as_str()).collect();

    if let Some(missing) = listed.difference(&present).next() {
        return Err(format!("cannot find the script {directory}/{missing}"));
    }

    let origin = Origin {
        directory,
        comment: &set.spec.comment,
    };

    files
        .iter()
        .filter(|file| listed.contains(file.path.as_str()))
        .map(|file| installed_script(source(file), &origin))
        .collect()
}

fn copies_of(
    set: &FileSet,
    directory: &str,
    files: &[NamedFile],
) -> Result<Vec<InstalledFile>, String> {
    if files.is_empty() {
        return Err(format!("cannot find any file in {directory}"));
    }

    let origin = Origin {
        directory,
        comment: &set.spec.comment,
    };
    let writable = set.spec.writable.unwrap_or(false);

    files
        .iter()
        .map(|file| installed_file(source(file), &origin, writable))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_files_below_the_directory_keep_their_name_and_their_mode() {
        let file = |executable: bool, content: &str| CommittedFile {
            executable,
            content: content.as_bytes().to_vec(),
        };
        let files = BTreeMap::from([
            ("files/tools/.config/conf".to_string(), file(false, "a")),
            ("files/tools/run".to_string(), file(true, "b")),
            ("files/tools-of-another-set/x".to_string(), file(false, "c")),
            ("scripts/files/tools/x".to_string(), file(false, "d")),
        ]);
        let found: Vec<(String, u32, Vec<u8>)> = files_below(&files, "files/tools")
            .into_iter()
            .map(|file| (file.path, file.mode, file.content))
            .collect();

        assert_eq!(
            found,
            [
                (".config/conf".to_string(), 0o644, b"a".to_vec()),
                ("run".to_string(), 0o755, b"b".to_vec()),
            ]
        );
        assert!(files_below(&files, "docs").is_empty());
    }
}
