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

const MOST_CHANGED_LETTERS: usize = 2;

pub fn suggestion<'a>(word: &str, known: impl IntoIterator<Item = &'a str>) -> String {
    nearest(word, known).map_or_else(String::new, |name| format!(", did you mean \"{name}\"?"))
}

pub fn nearest<'a>(word: &str, known: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    known
        .into_iter()
        .filter(|name| *name != word)
        .map(|name| (changed_letters(word, name), name))
        .min()
        .filter(|(changed, _)| *changed <= MOST_CHANGED_LETTERS && *changed < word.chars().count())
        .map(|(_, name)| name)
}

fn changed_letters(left: &str, right: &str) -> usize {
    let right: Vec<char> = right.chars().collect();
    let mut row: Vec<usize> = (0..=right.len()).collect();

    for (index, letter) in left.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = index + 1;

        for (at, other) in right.iter().enumerate() {
            let next = (diagonal + usize::from(letter != *other))
                .min(row[at] + 1)
                .min(row[at + 1] + 1);
            diagonal = std::mem::replace(&mut row[at + 1], next);
        }
    }

    row[right.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_word_with_few_changed_letters_is_suggested() {
        for (word, known, expected) in [
            ("gti", vec!["git", "go"], ", did you mean \"git\"?"),
            ("wls", vec!["linux", "wsl"], ", did you mean \"wsl\"?"),
            ("ab", vec!["cd"], ""),
            ("laptop", vec!["server"], ""),
            ("git", vec!["git"], ""),
        ] {
            assert_eq!(suggestion(word, known), expected, "{word}");
        }
    }
}
