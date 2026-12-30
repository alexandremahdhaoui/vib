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

use std::ops::RangeInclusive;

const BLOCK: &str = r#"# >>> vib >>> managed by vib, run "vib setup" to change this block
if [ -r "$HOME/.local/state/vib/shell.sh" ]; then
  . "$HOME/.local/state/vib/shell.sh"
fi
# <<< vib <<<
"#;

const START: &str = "# >>> vib >>>";
const END: &str = "# <<< vib <<<";

#[derive(Debug, PartialEq)]
pub struct MissingMark {
    pub line: usize,
    pub mark: &'static str,
}

#[derive(Debug, PartialEq)]
pub struct Edit {
    pub line: usize,
    pub lost: Option<String>,
}

#[derive(Debug, PartialEq)]
pub struct NewText {
    pub text: String,
    pub edits: Vec<Edit>,
}

struct Block {
    lines: RangeInclusive<usize>,
    edits: Vec<Edit>,
}

pub fn with_block(text: &str) -> Result<NewText, MissingMark> {
    let blocks = blocks_in(text)?;

    if !blocks.is_empty() {
        return Ok(rewritten(text, blocks, true));
    }

    let is_complete = text.is_empty() || text.ends_with('\n');
    let line_end = if is_complete { "" } else { "\n" };

    Ok(NewText {
        text: format!("{text}{line_end}{BLOCK}"),
        edits: Vec::new(),
    })
}

pub fn without_block(text: &str) -> Result<NewText, MissingMark> {
    Ok(rewritten(text, blocks_in(text)?, false))
}

pub fn has_no_block(text: &str) -> bool {
    blocks_in(text).is_ok_and(|blocks| blocks.is_empty())
}

fn rewritten(text: &str, blocks: Vec<Block>, keeps_the_first: bool) -> NewText {
    let mut new = String::new();

    for (number, line) in (1..).zip(text.split_inclusive('\n')) {
        let block = blocks
            .iter()
            .position(|block| block.lines.contains(&number));

        match block {
            None => new.push_str(line),
            Some(0) if keeps_the_first && blocks[0].edits.is_empty() => new.push_str(line),
            Some(0) if keeps_the_first && number == *blocks[0].lines.start() => new.push_str(BLOCK),
            Some(_) => {}
        }
    }

    NewText {
        text: new,
        edits: blocks.into_iter().flat_map(|block| block.edits).collect(),
    }
}

fn blocks_in(text: &str) -> Result<Vec<Block>, MissingMark> {
    let mut blocks = Vec::new();
    let mut start = None;

    for (number, line) in (1..).zip(text.lines()) {
        let is_start = line.starts_with(START);
        let is_end = line.starts_with(END);

        match start {
            Some(line) if is_start => return Err(MissingMark { line, mark: END }),
            None if is_end => {
                return Err(MissingMark {
                    line: number,
                    mark: START,
                })
            }
            None if is_start => start = Some(number),
            Some(open) if is_end => {
                blocks.push(block_at(text, open..=number));
                start = None;
            }
            _ => {}
        }
    }

    match start {
        Some(line) => Err(MissingMark { line, mark: END }),
        None => Ok(blocks),
    }
}

fn block_at(text: &str, lines: RangeInclusive<usize>) -> Block {
    let start = *lines.start();
    let present: Vec<&str> = text
        .split('\n')
        .skip(start - 1)
        .take(lines.clone().count())
        .collect();
    let expected: Vec<&str> = BLOCK.lines().collect();

    let mut edits: Vec<Edit> = (start..)
        .zip(&present)
        .map(|(line, text)| (line, text.trim_end_matches('\r')))
        .filter(|(_, text)| !expected.contains(text))
        .map(|(line, text)| Edit {
            line,
            lost: Some(text.to_string()),
        })
        .collect();

    if edits.is_empty() && present != expected {
        edits.push(Edit {
            line: start,
            lost: None,
        });
    }

    Block { lines, edits }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unedited(text: impl Into<String>) -> NewText {
        NewText {
            text: text.into(),
            edits: Vec::new(),
        }
    }

    #[test]
    fn the_block_goes_to_the_end_and_a_second_call_changes_nothing() {
        for (text, expected) in [
            ("", BLOCK.to_string()),
            ("a\n", format!("a\n{BLOCK}")),
            ("a", format!("a\n{BLOCK}")),
        ] {
            assert_eq!(with_block(text), Ok(unedited(expected.clone())));
            assert_eq!(with_block(&expected), Ok(unedited(expected)));
        }
    }

    #[test]
    fn a_second_block_disappears_and_every_other_line_stays() {
        let text = format!("a\n{BLOCK}b\n{BLOCK}c");

        assert_eq!(with_block(&text), Ok(unedited(format!("a\n{BLOCK}b\nc"))));
        assert_eq!(without_block(&text), Ok(unedited("a\nb\nc")));
    }

    #[test]
    fn a_file_without_a_block_keeps_every_byte() {
        for text in ["", "a", "a\r\nb\n\n"] {
            assert_eq!(without_block(text), Ok(unedited(text)));
        }
    }

    #[test]
    fn an_edited_block_gets_the_right_text_and_each_lost_line_is_named() {
        let end_only = BLOCK.lines().last().unwrap();
        let without_the_middle = format!("{}\n{end_only}\n", BLOCK.lines().next().unwrap());

        for (block, lost) in [
            (
                BLOCK.replace("fi\n", "export EDITOR=vim\nfi\nalias a=b\n"),
                vec![(5, Some("export EDITOR=vim")), (7, Some("alias a=b"))],
            ),
            (BLOCK.replace('\n', "\r\n"), vec![(2, None)]),
            (without_the_middle, vec![(2, None)]),
        ] {
            let text = format!("before\n{block}after\n");
            let edits: Vec<Edit> = lost
                .into_iter()
                .map(|(line, lost)| Edit {
                    line,
                    lost: lost.map(String::from),
                })
                .collect();

            let repaired = with_block(&text).unwrap();
            assert_eq!(repaired.text, format!("before\n{BLOCK}after\n"));
            assert_eq!(repaired.edits, edits);

            let removed = without_block(&text).unwrap();
            assert_eq!(removed.text, "before\nafter\n");
            assert_eq!(removed.edits, edits);
        }
    }

    #[test]
    fn a_block_with_one_mark_is_refused() {
        let start = "a\n# >>> vib >>> x\nb\n";
        let end = "a\n# <<< vib <<<\n";
        let two_starts = format!("# >>> vib >>> x\n{BLOCK}");

        for (text, line, mark) in [
            (start, 2, END),
            (end, 2, START),
            (two_starts.as_str(), 1, END),
        ] {
            assert_eq!(with_block(text), Err(MissingMark { line, mark }));
        }
    }

    #[test]
    fn only_a_text_without_any_mark_has_no_block() {
        assert!(has_no_block("") && has_no_block("a\nb"));
        assert!(!has_no_block(BLOCK) && !has_no_block("a\n# >>> vib >>> x\n"));
    }
}
