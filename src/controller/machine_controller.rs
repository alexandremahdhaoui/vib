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
use std::iter::successors;

use super::resource_controller::{
    chosen, refuse_an_invalid_namespace, text_of as text_of_code, ShellCode, Store,
};
use crate::controller::{ControllerError, MachineControllerImpl, MachineMethods, MachinePorts};
use crate::port::failure::Cause;
use crate::types::choices::Choices;
use crate::types::described_name::DescribedName;
use crate::types::file_set::FileSet;
use crate::types::machine_config::MachineConfig;
use crate::types::machine_ports::MachineChanges;
use crate::types::repository::Repository;
use crate::types::resource::Resource;
use crate::types::run::{
    FileContent, NamedFile, ReadFile, ReadFiles, ReadProgramOutput, ReadTypedDocuments,
    RemoveOtherManagedFiles, Variable, WriteFile, WriteManagedFile,
};
use crate::types::script_set::ScriptSet;
use crate::types::text::Text;
use crate::util::bash_mistakes::{
    mistakes_printed_by, ADVICE_FOR_EXTGLOB, FIRST_MISTAKE_OF_ALL_CODES_TOGETHER,
    FIRST_MISTAKE_OF_EACH_CODE, WITHOUT_EXTGLOB, WITH_EXTGLOB,
};
use crate::util::config_text::{
    entries_in, has_a_user_or_a_password, mistakes_in_config, with_entry, Entry,
};
use crate::util::generated_shell_code::{content_of, loader_of, path_of, source_of, LOADER};
use crate::util::installed_file::{
    installed_file, installed_script, without_dots, InstalledFile, Origin, SourceFile,
};
use crate::util::shell_block::{has_no_block, with_block, without_block, Edit, MissingMark};

const CONFIG_FILE: &str = ".config/vib/config.yaml";

const COMMON_SHELL_FILES: [&str; 3] = [".bash_profile", ".bashrc", ".zshrc"];

const FIRST_SYSTEM_COMMAND: &str = r#"for name; do
  if command -v "$name" > /dev/null; then
    echo "$name"
    exit 0
  fi
done
exit 3"#;

const NO_SYSTEM_COMMAND: i32 = 3;

const PATH_BELOW_HOME: &str = r#"case $1 in
  /*) path=$1 ;;
  *) path=${PWD%/}/$1 ;;
esac
home=${HOME%/}/
case $path in
  "$home"*) printf %s "${path#"$home"}" ;;
  *) exit 3 ;;
esac"#;

const OUTSIDE_OF_HOME: i32 = 3;

const SYSTEM_DIRECTORIES: &str = "/usr/bin:/bin:/usr/sbin:/sbin";

const MODE_OF_NEW_FILES: u32 = 0o644;

const OWNER_MAY_WRITE: u32 = 0o200;

const MODE_OF_SHELL_CODE: u32 = 0o444;

const OWNER_OF_SHELL_CODE: &str = "the shell code of all repositories";

impl MachineMethods for MachineControllerImpl {
    fn describe(
        &self,
        ports: &MachinePorts,
        input: DescribedName,
    ) -> Result<Text, ControllerError> {
        if input.name.is_empty() {
            return Err(ControllerError::missing_name_to_describe());
        }

        refuse_an_invalid_namespace(&input.repositories)?;

        if !input.namespace.is_empty() || input.repositories.is_empty() {
            chosen(&input.namespace, "", &input.repositories)?;
        }

        let is_asked = |repository: &&Repository| {
            input.namespace.is_empty() || input.namespace == repository.namespace
        };
        let is_a_path = input.name.contains('/');
        let path = if is_a_path {
            path_in_home_directory(ports, &input.name)?
        } else {
            None
        };
        let mut found = Vec::new();

        for repository in input.repositories.iter().filter(is_asked) {
            let store = store_of(ports, repository)?;

            for (_, file) in files_of(ports, repository, &store)? {
                let is_described = if is_a_path {
                    path.as_ref() == Some(&file.path)
                } else {
                    file.is_called(&input.name)
                };

                if is_described {
                    found.push(lines_of_file(ports, repository, &store, file)?);
                }
            }

            found.extend(store.resources_called(&input.name));
        }

        if found.is_empty() {
            return Err(ControllerError::nothing_to_describe(input.name));
        }

        let texts: Vec<String> = found.iter().map(|lines| aligned(lines)).collect();

        Ok(Text {
            text: texts.join("\n\n"),
        })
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
            Some(position) => repositories[position] = entry,
            None => repositories.push(entry),
        }

        let config = MachineConfig {
            namespace: String::new(),
            default_namespace: first_text(&input.default_namespace, &repositories[0].namespace),
            repositories,
        };

        self.sync(ports, config, changes)
    }

    fn sync(
        &self,
        ports: &MachinePorts,
        input: MachineConfig,
        changes: &mut MachineChanges,
    ) -> Result<(), ControllerError> {
        if input.repositories.is_empty() {
            return Err(ControllerError::no_repositories());
        }

        refuse_an_invalid_namespace(&input.repositories)?;

        if !input.default_namespace.is_empty() {
            chosen("", &input.default_namespace, &input.repositories)?;
        }

        if !input.namespace.is_empty() {
            chosen(&input.namespace, "", &input.repositories)?;
            changes.announce(format!("sync only {}", input.namespace));
        }

        let is_synced =
            |namespace: &str| input.namespace.is_empty() || input.namespace == namespace;

        let mut set_of_path: BTreeMap<String, String> = BTreeMap::new();
        let mut used_shell_file = None;
        let mut code_of_repositories = Vec::new();

        for repository in &input.repositories {
            let store = store_of(ports, repository)?;
            let (_, profile) = store.profile(&repository.profile)?;

            if let Some(shell_file) = &profile.spec.shell_file {
                if input.default_namespace.is_empty() {
                    return Err(ControllerError::missing_default_namespace());
                }

                if repository.namespace == input.default_namespace {
                    used_shell_file = Some(shell_file.clone());
                }
            }

            let code = store.shell_code_of_profile(&repository.profile)?;

            if !code.is_empty() {
                code_of_repositories.push((repository, code));
            }

            for (set, file) in files_of(ports, repository, &store)? {
                refuse_a_second_file(&mut set_of_path, &file.path, &set)?;

                if is_synced(&repository.namespace) {
                    changes.write_managed_file_in_home_dir(WriteManagedFile {
                        path: file.path,
                        mode: file.mode,
                        content: file.content,
                        owner: owner_of_files(repository),
                    });
                }
            }
        }

        refuse_invalid_shell_code(ports, &code_of_repositories)?;

        for (repository, code) in &code_of_repositories {
            let namespace = &repository.namespace;
            let path = path_of(namespace);
            refuse_a_second_file(&mut set_of_path, &path, &source_of(namespace))?;

            if is_synced(namespace) {
                changes.write_managed_file_in_home_dir(WriteManagedFile {
                    path,
                    mode: MODE_OF_SHELL_CODE,
                    content: content_of(namespace, &text_of_code(code)).into_bytes(),
                    owner: OWNER_OF_SHELL_CODE.to_string(),
                });
            }
        }

        if !code_of_repositories.is_empty() {
            let config = format!("~/{CONFIG_FILE}");
            let namespaces = input
                .repositories
                .iter()
                .map(|repository| repository.namespace.as_str());
            refuse_a_second_file(&mut set_of_path, LOADER, &config)?;

            changes.write_managed_file_in_home_dir(WriteManagedFile {
                path: LOADER.to_string(),
                mode: MODE_OF_SHELL_CODE,
                content: loader_of(&config, namespaces).into_bytes(),
                owner: OWNER_OF_SHELL_CODE.to_string(),
            });
        }

        refuse_a_file_below_a_file(&set_of_path)?;

        let shell_file = used_shell_file.as_deref();

        if let Some((path, set)) = shell_file.and_then(|path| set_of_path.get_key_value(path)) {
            return Err(ControllerError::invalid_file(format!(
                "{set}: cannot install ~/{path}, because the profile uses it as shellFile"
            )));
        }

        if is_synced(&input.default_namespace) {
            let others = COMMON_SHELL_FILES
                .into_iter()
                .filter(|path| Some(*path) != shell_file && !set_of_path.contains_key(*path));

            change_shell_files(ports, shell_file, others, changes)?;
        } else if let Some(path) = shell_file {
            announce_a_missing_block(ports, path, changes);
        }

        let (synced, unchanged): (Vec<&Repository>, Vec<&Repository>) = input
            .repositories
            .iter()
            .partition(|repository| is_synced(&repository.namespace));

        let shell_code_of_the_others = unchanged
            .iter()
            .flat_map(|repository| [LOADER.to_string(), path_of(&repository.namespace)]);

        changes.remove_other_managed_files_in_home_dir(RemoveOtherManagedFiles {
            keep: set_of_path
                .into_keys()
                .chain(shell_code_of_the_others)
                .collect(),
            owners: synced
                .into_iter()
                .map(owner_of_files)
                .chain([OWNER_OF_SHELL_CODE.to_string()])
                .collect(),
            unchanged_owners: unchanged.into_iter().map(owner_of_files).collect(),
        });

        Ok(())
    }
}

fn path_in_home_directory(
    ports: &MachinePorts,
    path: &str,
) -> Result<Option<String>, ControllerError> {
    let output = ports
        .reads
        .read_output_of_shell_program(ReadProgramOutput {
            arguments: ["-c", PATH_BELOW_HOME, "sh", path]
                .map(String::from)
                .to_vec(),
            environment: Vec::new(),
        })?;

    match output.exit_code {
        0 => Ok(std::str::from_utf8(&output.stdout)
            .ok()
            .and_then(without_dots)),
        OUTSIDE_OF_HOME => Ok(None),
        _ => Err(ControllerError::broken_shell()),
    }
}

fn lines_of_file(
    ports: &MachinePorts,
    repository: &Repository,
    store: &Store,
    file: InstalledFile,
) -> Result<Vec<(&'static str, String)>, ControllerError> {
    let parts: Vec<&str> = file.source.splitn(4, '/').collect();
    let (set, name) = (parts[2], parts[3]);
    let state = match read_home_file(ports, &file.path) {
        Err(error) => &with_every_cause(&error),
        Ok(None) => "not installed, run vib sync",
        Ok(Some(present)) if present.content == file.content && present.mode == file.mode => {
            "up to date"
        }
        Ok(Some(_)) if file.mode & OWNER_MAY_WRITE != 0 => "different from its source",
        Ok(Some(_)) => "different from its source, run vib diff",
    };
    let description = store.description_of(set, name);

    let mut lines = vec![
        ("Source", file.source.clone()),
        ("Installed", format!("~/{}", file.path)),
        ("Set", set.to_string()),
    ];
    lines.extend(description.map(|text| ("Description", text.to_string())));
    lines.push(("Profile", repository.profile.clone()));
    lines.push(("State", state.to_string()));

    Ok(lines)
}

fn with_every_cause(error: &dyn Error) -> String {
    let texts: Vec<String> = successors(Some(error), |error| (*error).source())
        .map(ToString::to_string)
        .collect();

    texts.join(": ")
}

fn aligned(lines: &[(&str, String)]) -> String {
    let lines: Vec<String> = lines
        .iter()
        .map(|(label, value)| format!("{label:<13}{value}"))
        .collect();

    lines.join("\n")
}

fn first_text(one: &str, other: &str) -> String {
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

fn refuse_an_unsafe_address(address: &str) -> Result<(), ControllerError> {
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

fn refuse_a_missing_repository(
    ports: &MachinePorts,
    entry: &Repository,
) -> Result<(), ControllerError> {
    let resources = ports.reads.read_files_in_data_dir(ReadFiles {
        path: format!("{}/resources", entry.namespace),
    });

    match (resources.map_err(during(entry))?, &entry.address) {
        (Some(_), _) => Ok(()),
        (None, Some(address)) => Err(ControllerError::missing_repository(
            &entry.namespace,
            address,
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

    let new =
        with_entry(text, &entry_of(entry)).ok_or_else(ControllerError::unknown_config_form)?;

    change_home_file(CONFIG_FILE, new, known, changes)
}

fn entry_of(repository: &Repository) -> Entry {
    Entry {
        namespace: repository.namespace.clone(),
        address: repository.address.clone(),
        profile: repository.profile.clone(),
    }
}

fn refuse_a_second_file(
    set_of_path: &mut BTreeMap<String, String>,
    path: &str,
    set: &str,
) -> Result<(), ControllerError> {
    match set_of_path.insert(path.to_string(), set.to_string()) {
        Some(earlier) => Err(ControllerError::invalid_file(format!(
            "{set}: ~/{path} is already installed by {earlier}"
        ))),
        None => Ok(()),
    }
}

fn refuse_invalid_shell_code(
    ports: &MachinePorts,
    code_of_repositories: &[(&Repository, Vec<ShellCode>)],
) -> Result<(), ControllerError> {
    for (repository, codes) in code_of_repositories {
        let namespace = &repository.namespace;
        let turned_on = codes.iter().position(|code| code.turns_on_extglob);
        let (without, with) =
            codes.split_at(turned_on.map_or(codes.len(), |position| position + 1));

        refuse_invalid_codes(ports, namespace, WITHOUT_EXTGLOB, 0, without)?;
        refuse_invalid_codes(
            ports,
            namespace,
            WITH_EXTGLOB,
            text_of_code(without).lines().count(),
            with,
        )?;
    }

    Ok(())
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

fn refuse_a_file_below_a_file(
    set_of_path: &BTreeMap<String, String>,
) -> Result<(), ControllerError> {
    for (path, set) in set_of_path {
        for (end, _) in path.match_indices('/') {
            let parent = &path[..end];

            if let Some(other) = set_of_path.get(parent) {
                return Err(ControllerError::invalid_file(format!(
                    "{set}: cannot install ~/{path}, because {other} installs a file at ~/{parent}"
                )));
            }
        }
    }

    Ok(())
}

fn owner_of_files(repository: &Repository) -> String {
    format!("repository \"{}\"", repository.namespace)
}

fn change_shell_files(
    ports: &MachinePorts,
    shell_file: Option<&str>,
    others: impl Iterator<Item = &'static str>,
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

fn text_of(file: &FileContent) -> Option<&str> {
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

fn missing_mark(path: &str, missing: &MissingMark) -> ControllerError {
    let MissingMark { line, mark } = missing;

    ControllerError::invalid_file(format!("~/{path}:{line}: missing \"{mark}\", delete the other lines of the vib block and run vib sync again"))
}

fn during(repository: &Repository) -> impl Fn(Cause) -> Cause + '_ {
    |cause| {
        cause.during(format!(
            "reading the repository of namespace \"{}\"",
            repository.namespace
        ))
    }
}

fn store_of(ports: &MachinePorts, repository: &Repository) -> Result<Store, ControllerError> {
    let namespace = &repository.namespace;
    let documents = ports
        .reads
        .read_typed_documents_in_data_dir(ReadTypedDocuments {
            path: format!("{namespace}/resources"),
        })
        .map_err(during(repository))?;

    Store::of(namespace, documents)
}

fn files_of(
    ports: &MachinePorts,
    repository: &Repository,
    store: &Store,
) -> Result<Vec<(String, InstalledFile)>, ControllerError> {
    let namespace = &repository.namespace;
    let files_in = |directory: &str| {
        let path = directory.to_string();
        let files = ports.reads.read_files_in_data_dir(ReadFiles { path });

        files
            .map(Option::unwrap_or_default)
            .map_err(during(repository))
    };
    let mut found = Vec::new();

    for document in store.sets_of_profile(&repository.profile)? {
        let installed = match &document.document {
            Resource::FileSet(set) => {
                let directory = format!("{namespace}/files/{}", set.metadata.name);

                copies_of(set, &directory, &files_in(&directory)?)
            }
            Resource::ScriptSet(set) => {
                let directory = format!("{namespace}/scripts/{}", set.metadata.name);
                refuse_a_hidden_system_command(ports, set, &document.path)?;

                scripts_of(set, &directory, &files_in(&directory)?)
            }
            Resource::DocSet(_)
            | Resource::ExpressionSet(_)
            | Resource::Profile(_)
            | Resource::Resolver(_) => continue,
        }
        .map_err(|mistake| {
            ControllerError::invalid_file(format!("{}: {mistake}", document.path))
        })?;

        found.extend(
            installed
                .into_iter()
                .map(|file| (document.path.clone(), file)),
        );
    }

    Ok(found)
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

fn scripts_of(
    set: &ScriptSet,
    directory: &str,
    files: &[NamedFile],
) -> Result<Vec<InstalledFile>, String> {
    let listed: BTreeSet<&str> = set
        .spec
        .scripts
        .iter()
        .map(|script| script.name.as_str())
        .collect();
    let present: BTreeSet<&str> = files.iter().map(|file| file.path.as_str()).collect();

    if let Some(missing) = listed.difference(&present).next() {
        return Err(format!("cannot find the script {directory}/{missing}"));
    }

    if let Some(unlisted) = present.difference(&listed).next() {
        return Err(format!(
            "missing script \"{unlisted}\", add its name and description or delete {directory}/{unlisted}"
        ));
    }

    let origin = Origin {
        directory,
        comment: &set.spec.comment,
    };

    files
        .iter()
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
