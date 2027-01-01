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

use super::machine_controller::{
    first_text, missing_mark, refuse_an_unsafe_address, text_of, CONFIG_FILE, RESOURCES,
};
use super::resource_controller::{mistakes_in_one_line, sentence, Store};
use crate::controller::{ControllerError, SetupControllerImpl, SetupMethods, SetupPorts};
use crate::types::applied::Applied;
use crate::types::choices::Choices;
use crate::types::edited_directory::EditedDirectory;
use crate::types::edited_file::EditedFile;
use crate::types::frame::Frame;
use crate::types::key::Key;
use crate::types::key_help::KeyHelp;
use crate::types::key_press::KeyPress;
use crate::types::line::Line;
use crate::types::part::Part;
use crate::types::repository::Repository;
use crate::types::run::{ReadFile, ReadTypedDocuments};
use crate::types::setup_options::SetupOptions;
use crate::types::setup_page::SetupPage;
use crate::types::setup_state::SetupState;
use crate::types::step::Step;
use crate::types::style::Style;
use crate::types::tick::Tick;
use crate::types::typed::Typed;
use crate::util::config_text::{
    default_namespace_in, entries_in, is_a_namespace, mistakes_in_config, skips_signatures_in,
    Entry,
};
use crate::util::near_word::nearest;
use crate::util::shell_block::{has_no_block, with_block, Edit};
use crate::util::wrapped_text::wrapped;

type Help = (&'static str, String);

const COLUMNS: usize = 78;

const NUMBER_OF_SETTINGS: usize = 3;

const ROW_OF_THE_REPOSITORY: usize = 0;

const ROW_OF_THE_PROFILE: usize = 1;

const ROW_OF_THE_SHELL_FILE: usize = 2;

const WHAT_A_REPOSITORY_IS: &str = "The Git repository with your aliases, functions, scripts and files. vib uses the repositories in ~/.local/share/vib. Nothing changes before you apply.";

const HOW_TO_GET_A_REPOSITORY: [&str; 6] = [
    "There is no repository in ~/.local/share/vib.",
    "",
    "1. Clone your repository in another terminal:",
    "   git clone ADDRESS ~/.local/share/vib/private",
    "2. Or link a local directory:",
    "   ln -s DIRECTORY ~/.local/share/vib/private",
];

impl SetupMethods for SetupControllerImpl {
    fn begin(&self, ports: &SetupPorts, input: SetupOptions) -> Result<Step, ControllerError> {
        if input.local_only && !input.repository.is_empty() {
            return Err(ControllerError::local_repository_with_address());
        }

        refuse_an_unsafe_address(&input.repository)?;

        let screen = Screen::read(ports)?;
        let namespace = first_text(&input.namespace, &screen.disk.default_namespace);
        let state = screen.disk.with_entry(
            SetupState {
                page: SetupPage::Overview,
                selected: 0,
                namespace: String::new(),
                address: String::new(),
                profile: String::new(),
                changes_signatures: input.insecure_skip_signature_verify
                    != screen.disk.skips_signatures,
                is_local: false,
                is_new: true,
                message: String::new(),
            },
            &namespace,
        );

        screen.shown(SetupState {
            address: match input.local_only {
                true => String::new(),
                false => first_text(&input.repository, &state.address),
            },
            is_local: input.local_only || state.is_local && input.repository.is_empty(),
            profile: first_text(&input.profile, &state.profile),
            ..state
        })
    }

    fn enter(&self, ports: &SetupPorts, input: Typed) -> Result<Step, ControllerError> {
        let screen = Screen::read(ports)?;
        let address = input.text.trim().to_string();
        let state = input.state;

        match refuse_an_unsafe_address(&address) {
            Err(error) => screen.shown(SetupState {
                message: sentence(error.to_string()),
                ..state
            }),
            Ok(()) => screen.shown(SetupState {
                is_local: address.is_empty(),
                address,
                ..on(SetupPage::Profiles, state)
            }),
        }
    }

    fn press(&self, ports: &SetupPorts, input: KeyPress) -> Result<Step, ControllerError> {
        let screen = Screen::read(ports)?;
        let state = input.state;

        match (input.key, state.page) {
            (Key::Quit, _) => Ok(Step {
                ends: true,
                ..screen.shown(state)?
            }),
            (Key::Up, _) => screen.shown(SetupState {
                selected: state.selected - 1,
                ..state
            }),
            (Key::Down, _) => screen.shown(SetupState {
                selected: state.selected + 1,
                ..state
            }),
            (Key::Back, SetupPage::Address) => screen.shown(on(SetupPage::Repositories, state)),
            (Key::Back, SetupPage::Profiles | SetupPage::Repositories) => {
                screen.shown(on(SetupPage::Overview, state))
            }
            (Key::Select, SetupPage::Overview) => screen.with_the_opened_row(state),
            (Key::Select, SetupPage::Repositories) => screen.with_the_selected_repository(state),
            (Key::Select, SetupPage::Profiles) => screen.with_the_selected_profile(state),
            (Key::Edit, SetupPage::Overview) => Ok(Step {
                edits: screen.selected_row(&state).edits,
                ..screen.shown(state)?
            }),
            (Key::Fix, SetupPage::Overview) => match screen.selected_row(&state).fix {
                Some(profile) => screen.applied_or_shown(SetupState { profile, ..state }),
                None => screen.shown(state),
            },
            (Key::Yes, SetupPage::Overview) => screen.applied_or_shown(state),
            (Key::Yes, SetupPage::Another) => {
                let without_a_choice = screen.disk.with_entry(state, "");

                screen.shown(on(SetupPage::Repositories, without_a_choice))
            }
            (Key::No, SetupPage::Another) => screen.shown(on(SetupPage::Complete, state)),
            _ => screen.shown(state),
        }
    }

    fn tick(&self, ports: &SetupPorts, input: Tick) -> Result<Step, ControllerError> {
        let state = input.state;
        let state = match input.applied {
            None => state,
            Some(Applied::Declined | Applied::Failed) => on(SetupPage::Overview, state),
            Some(Applied::Performed) => SetupState {
                changes_signatures: false,
                ..match state.is_new {
                    true => on(SetupPage::Another, state),
                    false => on(SetupPage::Overview, state),
                }
            },
        };

        Screen::read(ports)?.shown(state)
    }
}

fn on(page: SetupPage, state: SetupState) -> SetupState {
    SetupState {
        page,
        selected: 0,
        message: String::new(),
        ..state
    }
}

struct Disk {
    default_namespace: String,
    directories: Vec<String>,
    entries: Vec<Entry>,
    mistake: Option<String>,
    skips_signatures: bool,
}

impl Disk {
    fn read(ports: &SetupPorts) -> Result<Self, ControllerError> {
        let config = ports.reads.read_file_in_home_dir(ReadFile {
            path: CONFIG_FILE.to_string(),
        })?;
        let text = config.as_ref().map_or(Some(""), text_of);
        let entries = text.and_then(entries_in);
        let mistake = match &entries {
            None => Some(format!(
                "~/{CONFIG_FILE}: invalid file, press e to repair it"
            )),
            Some(_) => text.map(mistakes_in_config).and_then(|mistakes| {
                let mistake = mistakes.into_iter().next()?;

                Some(format!(
                    "~/{CONFIG_FILE}:{}:{}: {}",
                    mistake.line, mistake.column, mistake.message
                ))
            }),
        };
        let mut directories = ports
            .reads
            .read_directory_names_in_data_dir()?
            .unwrap_or_default();
        directories.retain(|name| is_a_namespace(name));

        Ok(Self {
            default_namespace: text.and_then(default_namespace_in).unwrap_or_default(),
            directories,
            entries: entries.unwrap_or_default(),
            mistake,
            skips_signatures: text.and_then(skips_signatures_in).unwrap_or_default(),
        })
    }

    fn entry(&self, namespace: &str) -> Option<&Entry> {
        let mut entries = self.entries.iter();

        entries.find(|entry| entry.namespace == namespace)
    }

    fn namespaces(&self) -> Vec<&str> {
        let in_the_config = self.entries.iter().map(|entry| entry.namespace.as_str());
        let others = self.directories.iter().map(String::as_str);

        in_the_config
            .chain(others.filter(|name| self.entry(name).is_none()))
            .collect()
    }

    fn with_entry(&self, state: SetupState, namespace: &str) -> SetupState {
        let entry = self.entry(namespace);
        let address = entry.and_then(|entry| entry.address.clone());

        SetupState {
            namespace: namespace.to_string(),
            is_local: entry.is_some() && address.is_none(),
            is_new: entry.is_none(),
            address: address.unwrap_or_default(),
            profile: entry.map_or_else(String::new, |entry| entry.profile.clone()),
            ..state
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Health {
    Ready,
    Edited,
    Unset,
    Waiting,
    Broken,
}

impl Health {
    fn part(self) -> Part {
        match self {
            Health::Ready => part("ok", Style::Good),
            Health::Edited => part("edited", Style::Warning),
            Health::Unset => part("not set", Style::Quiet),
            Health::Waiting => part("waiting", Style::Quiet),
            Health::Broken => part("error", Style::Bad),
        }
    }
}

struct Row {
    health: Health,
    value: String,
    details: Vec<String>,
    edits: Option<EditedFile>,
    fix: Option<String>,
}

impl Row {
    fn new(health: Health, value: impl Into<String>) -> Self {
        Self {
            health,
            value: value.into(),
            details: Vec::new(),
            edits: None,
            fix: None,
        }
    }

    fn with_details(self, details: impl IntoIterator<Item = String>) -> Self {
        Self {
            details: details.into_iter().collect(),
            ..self
        }
    }

    fn with_file(self, directory: EditedDirectory, path: &str) -> Self {
        Self {
            edits: Some(EditedFile {
                directory,
                path: path.to_string(),
            }),
            ..self
        }
    }
}

struct Page {
    lines: Vec<Vec<Part>>,
    choices: std::ops::Range<usize>,
    keys: Vec<Help>,
    input: Option<String>,
}

struct Screen<'a> {
    ports: &'a SetupPorts<'a>,
    disk: Disk,
}

impl<'a> Screen<'a> {
    fn read(ports: &'a SetupPorts<'a>) -> Result<Self, ControllerError> {
        Ok(Self {
            ports,
            disk: Disk::read(ports)?,
        })
    }

    fn shown(&self, state: SetupState) -> Result<Step, ControllerError> {
        let selected = usize::try_from(state.selected).unwrap_or_default();
        let last = self.number_of_choices(&state).saturating_sub(1);
        let selected = selected.min(last);
        let state = SetupState {
            selected: number(selected),
            ..state
        };
        let page = match state.page {
            SetupPage::Overview => self.overview(&state),
            SetupPage::Repositories => self.repositories(),
            SetupPage::Address => address(&state),
            SetupPage::Profiles => self.profiles(&state),
            SetupPage::Another => another(),
            SetupPage::Complete => complete(),
        };

        Ok(Step {
            frame: frame(page, selected),
            state,
            ends: false,
            edits: None,
            applies: None,
        })
    }

    fn number_of_choices(&self, state: &SetupState) -> usize {
        match state.page {
            SetupPage::Overview => NUMBER_OF_SETTINGS,
            SetupPage::Repositories => self.disk.namespaces().len(),
            SetupPage::Profiles => self
                .store(&state.namespace)
                .map_or(0, |store| store.profiles().len()),
            SetupPage::Address | SetupPage::Another | SetupPage::Complete => 0,
        }
    }

    fn with_the_opened_row(&self, state: SetupState) -> Result<Step, ControllerError> {
        let row = usize::try_from(state.selected).unwrap_or_default();
        let is_ready = |row: &Row| row.health == Health::Ready;

        match row {
            _ if self.disk.mistake.is_some() => self.shown(state),
            ROW_OF_THE_REPOSITORY => self.shown(on(SetupPage::Repositories, state)),
            ROW_OF_THE_PROFILE if is_ready(&self.repository(&state)) => {
                self.shown(on(SetupPage::Profiles, state))
            }
            _ => self.shown(state),
        }
    }

    fn with_the_selected_repository(&self, state: SetupState) -> Result<Step, ControllerError> {
        let namespaces = self.disk.namespaces();
        let selected = usize::try_from(state.selected).unwrap_or_default();
        let Some(namespace) = namespaces.get(selected) else {
            return self.shown(state);
        };
        let state = self.disk.with_entry(state, namespace);
        let page = match (state.is_new, state.profile.is_empty()) {
            (true, _) => SetupPage::Address,
            (false, true) => SetupPage::Profiles,
            (false, false) => SetupPage::Overview,
        };

        self.shown(on(page, state))
    }

    fn with_the_selected_profile(&self, state: SetupState) -> Result<Step, ControllerError> {
        let Ok(store) = self.store(&state.namespace) else {
            return self.shown(state);
        };
        let selected = usize::try_from(state.selected).unwrap_or_default();
        let Some(profile) = store.profiles().get(selected).copied() else {
            return self.shown(state);
        };

        self.applied_or_shown(SetupState {
            profile: profile.metadata.name.clone(),
            ..on(SetupPage::Overview, state)
        })
    }

    fn applied_or_shown(&self, state: SetupState) -> Result<Step, ControllerError> {
        let can_apply = self.can_apply(&state, &self.rows(&state));
        let repositories = self.disk.entries.iter().map(|entry| Repository {
            address: entry.address.clone(),
            namespace: entry.namespace.clone(),
            profile: entry.profile.clone(),
        });
        let choices = Choices {
            default_namespace: self.disk.default_namespace.clone(),
            force: false,
            insecure_skip_signature_verify: self.disk.skips_signatures != state.changes_signatures,
            local_only: state.is_local,
            namespace: state.namespace.clone(),
            profile: state.profile.clone(),
            repositories: repositories.collect(),
            repository: state.address.clone(),
        };

        Ok(Step {
            applies: can_apply.then_some(choices),
            ..self.shown(state)?
        })
    }

    fn can_apply(&self, state: &SetupState, rows: &[Row; NUMBER_OF_SETTINGS]) -> bool {
        let [repository, profile, shell_file] = rows.each_ref().map(|row| row.health);

        repository == Health::Ready
            && profile == Health::Ready
            && !matches!(shell_file, Health::Broken | Health::Waiting)
            && !self.is_set_up(state, rows)
    }

    fn is_set_up(&self, state: &SetupState, rows: &[Row; NUMBER_OF_SETTINGS]) -> bool {
        let chosen = Entry {
            namespace: state.namespace.clone(),
            address: (!state.is_local).then(|| state.address.clone()),
            profile: state.profile.clone(),
        };

        self.disk.entry(&state.namespace) == Some(&chosen)
            && !state.changes_signatures
            && rows.iter().all(|row| row.health == Health::Ready)
    }

    fn store(&self, namespace: &str) -> Result<Store, ControllerError> {
        let documents = self
            .ports
            .reads
            .read_typed_documents_in_data_dir(ReadTypedDocuments {
                path: format!("{namespace}/{RESOURCES}"),
            })?;

        Store::of(namespace, documents)
    }

    fn selected_row(&self, state: &SetupState) -> Row {
        let [repository, profile, shell_file] = self.rows(state);

        match usize::try_from(state.selected).unwrap_or_default() {
            ROW_OF_THE_REPOSITORY => repository,
            ROW_OF_THE_PROFILE => profile,
            _ => shell_file,
        }
    }

    fn rows(&self, state: &SetupState) -> [Row; NUMBER_OF_SETTINGS] {
        let repository = self.repository(state);

        if repository.health != Health::Ready {
            return [
                repository,
                Row::new(Health::Waiting, "choose a repository first"),
                Row::new(Health::Waiting, "choose a profile first"),
            ];
        }

        let store = self.store(&state.namespace);
        let profile = profile(store.as_ref(), state);
        let shell_file = match &store {
            Ok(store) if profile.health == Health::Ready => {
                self.shell_file(self.path_of_the_shell_file(state, store).as_deref())
            }
            _ => Row::new(Health::Waiting, "choose a profile first"),
        };

        [repository, profile, shell_file]
    }

    fn path_of_the_shell_file(&self, state: &SetupState, chosen: &Store) -> Option<String> {
        let shell_file_in = |store: &Store, profile: &str| {
            let (_, profile) = store.profile(profile).ok()?;

            profile.spec.shell_file.clone()
        };
        let default = match self.disk.default_namespace.as_str() {
            "" => self.disk.entries.first(),
            namespace => self.disk.entry(namespace),
        };

        match default.filter(|default| default.namespace != state.namespace) {
            Some(default) => shell_file_in(&self.store(&default.namespace).ok()?, &default.profile),
            None => shell_file_in(chosen, &state.profile),
        }
    }

    fn repository(&self, state: &SetupState) -> Row {
        let namespace = &state.namespace;

        if let Some(mistake) = &self.disk.mistake {
            return Row::new(Health::Broken, format!("~/{CONFIG_FILE}"))
                .with_details([mistake.clone()])
                .with_file(EditedDirectory::HomeDir, CONFIG_FILE);
        }

        if namespace.is_empty() {
            return Row::new(Health::Unset, "").with_details([WHAT_A_REPOSITORY_IS.to_string()]);
        }

        if !self.disk.directories.contains(namespace) {
            return Row::new(Health::Broken, namespace).with_details([
                format!("The directory ~/.local/share/vib/{namespace} does not exist."),
                format!("Clone your repository to this directory, or link a local directory with ln -s DIRECTORY ~/.local/share/vib/{namespace}"),
            ]);
        }

        let place = match (state.address.is_empty(), state.is_local) {
            (true, false) => {
                return Row::new(Health::Unset, namespace).with_details([
                    "Press enter to choose the repository and its address.".to_string(),
                ]);
            }
            (true, true) => "only on this computer",
            (false, _) => &state.address,
        };
        let row = Row::new(Health::Ready, format!("{namespace}, {place}"));

        match self.disk.entry(namespace) {
            Some(_) => row.with_file(EditedDirectory::HomeDir, CONFIG_FILE),
            None => row,
        }
    }

    fn shell_file(&self, path: Option<&str>) -> Row {
        let Some(path) = path else {
            return Row::new(Health::Ready, "none").with_details([
                "The profile has no shellFile, so vib changes no shell file.".to_string(),
            ]);
        };
        let read = self.ports.reads.read_file_in_home_dir(ReadFile {
            path: path.to_string(),
        });
        let row = |health| {
            Row::new(health, format!("~/{path}")).with_file(EditedDirectory::HomeDir, path)
        };
        let new = Row::new(Health::Unset, format!("~/{path}")).with_details([format!(
            "vib adds a short block to ~/{path} after you apply."
        )]);
        let file = match read {
            Err(error) => {
                let error = ControllerError::from(error);

                return row(Health::Broken).with_details([sentence(mistakes_in_one_line(&error))]);
            }
            Ok(None) => return new,
            Ok(Some(file)) => file,
        };
        let Some(text) = text_of(&file) else {
            return row(Health::Broken).with_details([format!("~/{path}: the file is not UTF-8.")]);
        };

        match with_block(text) {
            Err(missing) => row(Health::Broken)
                .with_details([sentence(missing_mark(path, &missing).to_string())]),
            Ok(_) if has_no_block(text) => new,
            Ok(written) if written.edits.is_empty() => row(Health::Ready),
            Ok(written) => row(Health::Edited).with_details(explained(path, &written.edits)),
        }
    }

    fn overview(&self, state: &SetupState) -> Page {
        let rows = self.rows(state);
        let can_apply = self.can_apply(state, &rows);
        let ready = rows.iter().filter(|row| row.health == Health::Ready);
        let summary = match (self.is_set_up(state, &rows), can_apply) {
            (true, _) => part("Everything is set up", Style::Good),
            (false, true) => part("Press y to see the changes and apply them", Style::Strong),
            (false, false) => part(
                format!("{} of {NUMBER_OF_SETTINGS} settings ready", ready.count()),
                Style::Quiet,
            ),
        };
        let selected = usize::try_from(state.selected).unwrap_or_default();
        let labels = ["repository", "profile", "shell file"];
        let mut lines = vec![
            vec![part("vib setup", Style::Strong)],
            vec![summary],
            vec![],
        ];
        let first = lines.len();

        for (label, row) in labels.iter().zip(&rows) {
            let health = row.health.part();

            lines.push(vec![
                part(format!("{label:<13}"), Style::Plain),
                part(format!("{:<10}", health.text), health.style),
                part(&row.value, Style::Plain),
            ]);
        }

        let choices = first..lines.len();
        let row = &rows[selected.min(ROW_OF_THE_SHELL_FILE)];
        let is_a_mistake = matches!(row.health, Health::Broken | Health::Edited);
        lines.push(vec![]);
        lines.extend(paragraphs(
            &row.details,
            if is_a_mistake {
                Style::Bad
            } else {
                Style::Plain
            },
        ));

        let can_open = self.disk.mistake.is_none()
            && match selected {
                ROW_OF_THE_REPOSITORY => true,
                ROW_OF_THE_PROFILE => rows[ROW_OF_THE_REPOSITORY].health == Health::Ready,
                _ => false,
            };
        let keys = [
            Some(help("↑↓", "move")),
            can_open.then(|| help("enter", "select")),
            can_apply.then(|| help("y", "apply")),
            row.fix.as_ref().map(|fix| help("f", format!("use {fix}"))),
            row.edits.as_ref().map(|_| help("e", "open in the editor")),
            Some(help("r", "refresh")),
            Some(help("q", "quit")),
        ];

        Page {
            lines,
            choices,
            keys: keys.into_iter().flatten().collect(),
            input: None,
        }
    }

    fn repositories(&self) -> Page {
        let namespaces = self.disk.namespaces();
        let title = vec![part("Repository", Style::Strong)];

        if namespaces.is_empty() {
            let steps = HOW_TO_GET_A_REPOSITORY.map(|line| vec![part(line, Style::Plain)]);

            return Page {
                lines: [title].into_iter().chain(steps).collect(),
                choices: 0..0,
                keys: vec![help("r", "refresh"), help("esc", "back"), help("q", "quit")],
                input: None,
            };
        }

        let question = "Which repository do you want to use on this machine?";
        let width = width_of(namespaces.iter().copied());
        let row = |namespace: &&str| {
            let place = match self.disk.entry(namespace) {
                Some(Entry {
                    address: Some(address),
                    ..
                }) => address.clone(),
                Some(_) => "only on this computer".to_string(),
                None => format!("~/.local/share/vib/{namespace}"),
            };

            vec![
                part(format!("{namespace:<width$}"), Style::Plain),
                part(place, Style::Quiet),
            ]
        };

        list(title, question, namespaces.iter().map(row).collect())
    }

    fn profiles(&self, state: &SetupState) -> Page {
        let title = vec![part("Profile", Style::Strong)];
        let store = match self.store(&state.namespace) {
            Ok(store) => store,
            Err(error) => {
                let mistake = [sentence(mistakes_in_one_line(&error))];

                return Page {
                    lines: [title]
                        .into_iter()
                        .chain(paragraphs(&mistake, Style::Bad))
                        .collect(),
                    choices: 0..0,
                    keys: vec![help("r", "refresh"), help("esc", "back"), help("q", "quit")],
                    input: None,
                };
            }
        };
        let profiles = store.profiles();
        let question = match profiles.is_empty() {
            true => format!("The repository {} has no profile yet.", state.namespace),
            false => format!(
                "Which profile of {} do you want to use on this machine?",
                state.namespace
            ),
        };
        let width = width_of(
            profiles
                .iter()
                .map(|profile| profile.metadata.name.as_str()),
        );
        let rows = profiles.iter().map(|profile| {
            let shell_file = profile.spec.shell_file.as_ref();
            let shell_file =
                shell_file.map_or("no shell file".to_string(), |path| format!("~/{path}"));

            vec![
                part(format!("{:<width$}", profile.metadata.name), Style::Plain),
                part(
                    format!(
                        "{:<10}{shell_file}",
                        number_of_sets(profile.spec.refs.len())
                    ),
                    Style::Quiet,
                ),
            ]
        });

        list(title, &question, rows.collect())
    }
}

fn profile(store: Result<&Store, &ControllerError>, state: &SetupState) -> Row {
    let name = &state.profile;
    let broken = |mistake: &ControllerError, other_file: Option<&str>| {
        let text = mistakes_in_one_line(mistake);
        let file = text
            .trim_start_matches("invalid file ")
            .split(':')
            .next()
            .filter(|path| path.ends_with(".yaml"));
        let row = Row::new(Health::Broken, name).with_details([sentence(text.clone())]);

        match file.or(other_file) {
            Some(path) => row.with_file(EditedDirectory::DataDir, path),
            None => row,
        }
    };
    let store = match store {
        Ok(store) => store,
        Err(mistake) => return broken(mistake, None),
    };
    let profiles = store.profiles();
    let names: Vec<&str> = profiles
        .iter()
        .map(|profile| profile.metadata.name.as_str())
        .collect();
    let available = format!("Available profiles: {}", names.join(", "));

    if name.is_empty() {
        return Row::new(Health::Unset, "").with_details([available]);
    }

    let (path, found) = match store.profile(name) {
        Ok(found) => found,
        Err(mistake) => {
            let row = broken(&mistake, None);
            let details = row.details.clone().into_iter().chain([available]);

            return Row {
                fix: nearest(name, names.iter().copied()).map(str::to_string),
                ..row.with_details(details)
            };
        }
    };

    match store.shell_code_of_profile(name) {
        Err(mistake) => broken(&mistake, Some(path)),
        Ok(_) => Row::new(
            Health::Ready,
            format!("{name}, {}", number_of_sets(found.spec.refs.len())),
        )
        .with_file(EditedDirectory::DataDir, path),
    }
}

fn explained(path: &str, edits: &[Edit]) -> Vec<String> {
    let lines = edits.iter().map(|Edit { line, lost }| match lost {
        Some(lost) => {
            format!("~/{path}:{line}: vib manages this block, but this line is yours: {lost}")
        }
        None => {
            format!("~/{path}:{line}: vib manages this block, and a line of vib is missing here")
        }
    });
    let advice = "To keep your lines, press e and move them outside of the block. Press y to overwrite the block.";

    lines.chain([advice.to_string()]).collect()
}

fn address(state: &SetupState) -> Page {
    let mut lines = vec![
        vec![part(
            format!("Repository {}", state.namespace),
            Style::Strong,
        )],
        vec![part("Address   ", Style::Plain)],
        vec![],
    ];
    let help_for_the_address = [
        "Example: git@github.com:you/your-setup.git".to_string(),
        "Leave the address empty if the repository exists only on this computer.".to_string(),
    ];
    let input_line = 1;

    lines.extend(paragraphs(std::slice::from_ref(&state.message), Style::Bad));
    lines.extend(paragraphs(&help_for_the_address, Style::Quiet));

    Page {
        lines,
        choices: input_line..input_line,
        keys: vec![help("enter", "continue"), help("esc", "back")],
        input: Some(state.address.clone()),
    }
}

fn another() -> Page {
    let question = "Do you want to add another repository, for example of your team?";

    Page {
        lines: vec![vec![part(question, Style::Strong)]],
        choices: 0..0,
        keys: vec![help("y", "yes"), help("n", "no"), help("q", "quit")],
        input: None,
    }
}

fn complete() -> Page {
    let text = "Setup complete. Open a new terminal or run: exec $SHELL";

    Page {
        lines: vec![vec![part(text, Style::Good)]],
        choices: 0..0,
        keys: vec![help("q", "quit")],
        input: None,
    }
}

fn list(title: Vec<Part>, question: &str, rows: Vec<Vec<Part>>) -> Page {
    let mut lines = vec![title, vec![part(question, Style::Plain)], vec![]];
    let first = lines.len();
    lines.extend(rows);

    Page {
        choices: first..lines.len(),
        lines,
        keys: vec![
            help("↑↓", "move"),
            help("enter", "select"),
            help("esc", "back"),
            help("q", "quit"),
        ],
        input: None,
    }
}

fn frame(page: Page, selected: usize) -> Frame {
    let last_line = page.lines.len().saturating_sub(1);
    let selected = last_line.min(page.choices.start + selected);
    let marked = |(index, parts): (usize, Vec<Part>)| {
        let mark = match page.choices.contains(&index) {
            true if index == selected => Some(part("> ", Style::Strong)),
            true => Some(part("  ", Style::Plain)),
            false => None,
        };

        Line {
            parts: mark.into_iter().chain(parts).collect(),
        }
    };

    Frame {
        lines: page.lines.into_iter().enumerate().map(marked).collect(),
        selected: number(selected),
        keys: page
            .keys
            .into_iter()
            .map(|(key, description)| KeyHelp {
                key: key.to_string(),
                description,
            })
            .collect(),
        input: page.input,
    }
}

fn paragraphs(texts: &[String], style: Style) -> impl Iterator<Item = Vec<Part>> + '_ {
    texts
        .iter()
        .flat_map(|text| wrapped(text, COLUMNS))
        .map(move |line| vec![part(line, style)])
}

fn help(key: &'static str, description: impl Into<String>) -> Help {
    (key, description.into())
}

fn part(text: impl Into<String>, style: Style) -> Part {
    Part {
        text: text.into(),
        style,
    }
}

fn number_of_sets(sets: usize) -> String {
    match sets {
        1 => "1 set".to_string(),
        _ => format!("{sets} sets"),
    }
}

fn width_of<'a>(names: impl Iterator<Item = &'a str>) -> usize {
    let space_between_columns = 3;

    names
        .map(|name| name.chars().count())
        .max()
        .unwrap_or_default()
        + space_between_columns
}

fn number(value: usize) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}
