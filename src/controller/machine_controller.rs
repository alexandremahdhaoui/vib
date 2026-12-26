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

use super::resource_controller::Store;
use crate::controller::{ControllerError, MachineControllerImpl, MachineMethods, MachinePorts};
use crate::port::failure::Cause;
use crate::types::file_set::FileSet;
use crate::types::machine_config::MachineConfig;
use crate::types::machine_ports::MachineChanges;
use crate::types::repository::Repository;
use crate::types::resource::Resource;
use crate::types::run::{
    NamedFile, ReadFiles, ReadTypedDocuments, RemoveOtherManagedFiles, WriteManagedFile,
};
use crate::types::script_set::ScriptSet;
use crate::util::installed_file::{installed_file, installed_script, InstalledFile, Origin};

impl MachineMethods for MachineControllerImpl {
    fn sync(
        &self,
        ports: &MachinePorts,
        input: MachineConfig,
        changes: &mut MachineChanges,
    ) -> Result<(), ControllerError> {
        if !input.namespace.is_empty() {
            return Err(ControllerError::namespace_of_sync());
        }

        if input.repositories.is_empty() {
            return Err(ControllerError::no_repositories());
        }

        let mut set_of_path: BTreeMap<String, String> = BTreeMap::new();

        for repository in &input.repositories {
            for (set, file) in files_of(ports, repository)? {
                if let Some(earlier) = set_of_path.insert(file.path.clone(), set.clone()) {
                    return Err(ControllerError::invalid_file(format!(
                        "{set}: ~/{} is already installed by {earlier}",
                        file.path
                    )));
                }

                changes.write_managed_file_in_home_dir(WriteManagedFile {
                    path: file.path,
                    mode: file.mode,
                    content: file.content,
                });
            }
        }

        changes.remove_other_managed_files_in_home_dir(RemoveOtherManagedFiles {
            keep: set_of_path.into_keys().collect(),
        });

        Ok(())
    }
}

fn files_of(
    ports: &MachinePorts,
    repository: &Repository,
) -> Result<Vec<(String, InstalledFile)>, ControllerError> {
    let namespace = &repository.namespace;
    let during = |cause: Cause| {
        cause.during(format!(
            "reading the repository of namespace \"{namespace}\""
        ))
    };
    let files_in = |directory: &str| {
        let path = directory.to_string();
        let files = ports.reads.read_files_in_data_dir(ReadFiles { path });

        files.map(Option::unwrap_or_default).map_err(during)
    };

    let documents = ports
        .reads
        .read_typed_documents_in_data_dir(ReadTypedDocuments {
            path: format!("{namespace}/resources"),
        })
        .map_err(during)?;
    let store = Store::of(namespace, documents)?;
    let mut found = Vec::new();

    for document in store.sets_of_profile(&repository.profile)? {
        let installed = match &document.document {
            Resource::FileSet(set) => {
                let directory = format!("{namespace}/files/{}", set.metadata.name);

                copies_of(set, &directory, &files_in(&directory)?)
            }
            Resource::ScriptSet(set) => {
                let directory = format!("{namespace}/scripts/{}", set.metadata.name);

                scripts_of(set, &directory, &files_in(&directory)?)
            }
            Resource::ExpressionSet(_) | Resource::Profile(_) | Resource::Resolver(_) => continue,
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
        .map(|file| installed_script(file, &origin))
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
        .map(|file| installed_file(file, &origin, writable))
        .collect()
}
