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
if [ -x "$HOME/.local/bin/vib" ]; then
  eval "$("$HOME/.local/bin/vib" render)"
fi
# <<< vib <<<
"#;

const START: &str = "# >>> vib >>>";
const END: &str = "# <<< vib <<<";

#[derive(Debug, PartialEq)]
pub struct WrongBlock {
    pub line: usize,
    pub message: String,
}

pub fn with_block(text: &str) -> Result<String, WrongBlock> {
    let blocks = blocks_in(text)?;

    if let Some((_, others)) = blocks.split_first() {
        return Ok(without_lines(text, others));
    }

    let is_complete = text.is_empty() || text.ends_with('\n');
    let line_end = if is_complete { "" } else { "\n" };

    Ok(format!("{text}{line_end}{BLOCK}"))
}

pub fn without_block(text: &str) -> Result<String, WrongBlock> {
    Ok(without_lines(text, &blocks_in(text)?))
}

fn without_lines(text: &str, removed: &[RangeInclusive<usize>]) -> String {
    (1..)
        .zip(text.split_inclusive('\n'))
        .filter(|(number, _)| !removed.iter().any(|lines| lines.contains(number)))
        .map(|(_, line)| line)
        .collect()
}

fn blocks_in(text: &str) -> Result<Vec<RangeInclusive<usize>>, WrongBlock> {
    let mut blocks = Vec::new();
    let mut start = None;

    for (number, line) in (1..).zip(text.lines()) {
        let is_start = line.starts_with(START);
        let is_end = line.starts_with(END);

        match start {
            Some(open) if is_start => return Err(incomplete(open, END)),
            None if is_end => return Err(incomplete(number, START)),
            None if is_start => start = Some(number),
            Some(open) if is_end => {
                refuse_an_edit(text, open, number)?;
                blocks.push(open..=number);
                start = None;
            }
            _ => {}
        }
    }

    match start {
        Some(open) => Err(incomplete(open, END)),
        None => Ok(blocks),
    }
}

fn incomplete(line: usize, missing: &str) -> WrongBlock {
    WrongBlock {
        line,
        message: format!(
            "missing \"{missing}\", delete the other lines of the vib block and run vib sync again"
        ),
    }
}

fn refuse_an_edit(text: &str, start: usize, end: usize) -> Result<(), WrongBlock> {
    let present = text.split('\n').skip(start - 1).take(end + 1 - start);
    let mut expected = BLOCK.lines();

    for (number, line) in (start..).zip(present) {
        if expected.next() != Some(line) {
            return Err(edited(number, start, end));
        }
    }

    match expected.next() {
        Some(_) => Err(edited(end, start, end)),
        None => Ok(()),
    }
}

fn edited(line: usize, start: usize, end: usize) -> WrongBlock {
    WrongBlock {
        line,
        message: format!(
            "the vib block was edited, delete lines {start} to {end} and run vib sync again"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_block_goes_to_the_end_and_a_second_call_changes_nothing() {
        for (text, expected) in [
            ("", BLOCK.to_string()),
            ("a\n", format!("a\n{BLOCK}")),
            ("a", format!("a\n{BLOCK}")),
        ] {
            let once = with_block(text).unwrap();

            assert_eq!(once, expected);
            assert_eq!(with_block(&once).unwrap(), once);
        }
    }

    #[test]
    fn a_second_block_disappears_and_every_other_line_stays() {
        let text = format!("a\n{BLOCK}b\n{BLOCK}c");

        assert_eq!(with_block(&text).unwrap(), format!("a\n{BLOCK}b\nc"));
        assert_eq!(without_block(&text).unwrap(), "a\nb\nc");
    }

    #[test]
    fn a_file_without_a_block_keeps_every_byte() {
        for text in ["", "a", "a\r\nb\n\n"] {
            assert_eq!(without_block(text).unwrap(), text);
        }
    }

    #[test]
    fn an_edited_block_is_refused_with_its_line() {
        let start_and_end =
            "# >>> vib >>> managed by vib, run \"vib setup\" to change this block\n# <<< vib <<<\n";

        for (text, line) in [
            (BLOCK.replace(" render", " render | grep -v gs"), 3),
            (BLOCK.replace("fi\n", "fi\nalias a=b\n"), 5),
            (BLOCK.replace('\n', "\r\n"), 1),
            (start_and_end.to_string(), 2),
        ] {
            let refused = with_block(&text).unwrap_err();

            assert_eq!(refused.line, line, "{text}");
            assert_eq!(without_block(&text).unwrap_err(), refused);
        }
    }

    #[test]
    fn a_block_with_one_mark_is_refused() {
        let start = "a\n# >>> vib >>> x\nb\n";
        let end = "a\n# <<< vib <<<\n";
        let two_starts = format!("# >>> vib >>> x\n{BLOCK}");

        for (text, line, missing) in [
            (start, 2, END),
            (end, 2, START),
            (two_starts.as_str(), 1, END),
        ] {
            let refused = with_block(text).unwrap_err();

            assert_eq!(refused.line, line);
            assert!(refused
                .message
                .starts_with(&format!("missing \"{missing}\"")));
        }
    }
}
