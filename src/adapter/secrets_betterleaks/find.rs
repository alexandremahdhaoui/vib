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

use rust_betterleaks::{search, Part, Reason};

use super::SecretsBetterleaks;
use crate::port::failure::Cause;
use crate::types::found_secret::FoundSecret;
use crate::types::searched_commits::SearchedCommits;
use crate::types::searched_part::SearchedPart;
use crate::types::unsearched_file::UnsearchedFile;
use crate::types::unsearched_reason::UnsearchedReason;

pub fn find(
    adapter: &SecretsBetterleaks,
    path: &str,
    known: Option<String>,
    commit: &str,
    new_branch: Option<String>,
) -> Result<SearchedCommits, Cause> {
    let repository = adapter.directory.join(path);
    let found = search(
        repository.as_os_str(),
        known.as_deref(),
        commit,
        new_branch.as_deref(),
    )
    .map_err(Cause::new)?;
    let secrets = found.findings.into_iter().map(|secret| FoundSecret {
        commit: secret.commit,
        part: match secret.part {
            Part::Author => SearchedPart::Author,
            Part::Branch => SearchedPart::Branch,
            Part::Content => SearchedPart::Content,
            Part::Message => SearchedPart::Message,
            Part::Name => SearchedPart::Name,
        },
        path: secret.path,
        line: secret.line,
        rule: secret.rule,
    });
    let unsearched = found.unsearched.into_iter().map(|file| UnsearchedFile {
        commit: file.commit,
        exception: file.exception,
        path: file.path,
        reason: match file.reason {
            Reason::Binary => UnsearchedReason::Binary,
            Reason::GitLfs => UnsearchedReason::GitLfs,
            Reason::KeyStore => UnsearchedReason::KeyStore,
            Reason::TooLarge => UnsearchedReason::TooLarge,
        },
    });

    Ok(SearchedCommits {
        secrets: secrets.collect(),
        unsearched: unsearched.collect(),
    })
}
