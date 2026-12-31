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

pub fn has_a_signing_key(settings: &str) -> bool {
    let last = |name: &str| {
        settings
            .lines()
            .filter_map(|line| line.split_once(' '))
            .filter(|(key, _)| *key == name)
            .map(|(_, value)| value)
            .next_back()
    };
    let has_a_key = ["user.signingkey", "gpg.ssh.defaultkeycommand"]
        .into_iter()
        .any(|name| last(name).is_some_and(|value| !value.is_empty()));

    last("gpg.format") == Some("ssh") && has_a_key
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_signature_needs_the_ssh_format_and_a_key_or_a_command_for_the_key() {
        for settings in [
            "gpg.format ssh\nuser.signingkey ~/.ssh/key.pub\n",
            "gpg.ssh.defaultkeycommand ssh-add -L\ngpg.format ssh\n",
            "gpg.format openpgp\nuser.signingkey ~/.ssh/key.pub\ngpg.format ssh\n",
        ] {
            assert!(has_a_signing_key(settings), "{settings}");
        }

        for settings in [
            "",
            "gpg.format ssh\n",
            "gpg.format ssh\nuser.signingkey \n",
            "user.signingkey 3AA5C34371567BD2\n",
            "gpg.format ssh\nuser.signingkey ~/.ssh/key.pub\ngpg.format openpgp\n",
        ] {
            assert!(!has_a_signing_key(settings), "{settings}");
        }
    }
}
