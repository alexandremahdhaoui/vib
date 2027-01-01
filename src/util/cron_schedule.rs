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

const SHORTCUTS: [&str; 6] = [
    "@daily", "@hourly", "@monthly", "@reboot", "@weekly", "@yearly",
];

const MONTHS: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];

const WEEKDAYS: [&str; 7] = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];

struct Field {
    title: &'static str,
    first: usize,
    last: usize,
    names: &'static [&'static str],
}

const FIELDS: [Field; 5] = [
    Field {
        title: "minute",
        first: 0,
        last: 59,
        names: &[],
    },
    Field {
        title: "hour",
        first: 0,
        last: 23,
        names: &[],
    },
    Field {
        title: "day",
        first: 1,
        last: 31,
        names: &[],
    },
    Field {
        title: "month",
        first: 1,
        last: 12,
        names: &MONTHS,
    },
    Field {
        title: "weekday",
        first: 0,
        last: 7,
        names: &WEEKDAYS,
    },
];

pub fn mistake_in_schedule(schedule: &str) -> Option<String> {
    if SHORTCUTS.contains(&schedule) {
        return None;
    }

    let parts: Vec<&str> = schedule.split(' ').collect();

    if parts.len() != FIELDS.len() || parts.contains(&"") {
        return Some(format!(
            "invalid schedule {schedule:?}, expected 5 fields with one space between them, for example \"0 3 * * *\", or one of {}",
            SHORTCUTS.join(", ")
        ));
    }

    FIELDS.iter().zip(parts).find_map(|(field, part)| {
        Some(format!(
            "invalid schedule {schedule:?}, {}",
            field.mistake_in(part)?
        ))
    })
}

impl Field {
    fn mistake_in(&self, part: &str) -> Option<String> {
        part.split(',').find_map(|item| self.mistake_in_item(item))
    }

    fn mistake_in_item(&self, item: &str) -> Option<String> {
        let (range, step) = item
            .split_once('/')
            .map_or((item, None), |(range, step)| (range, Some(step)));

        if let Some(step) = step.filter(|step| !matches!(number(step), Some(1..))) {
            return Some(format!(
                "the step {step:?} of the {} must be a number above 0",
                self.title
            ));
        }

        if range == "*" {
            return None;
        }

        if step.is_some() && !range.contains('-') {
            return Some(format!(
                "the step of the {} needs a range, for example {}-{}/2",
                self.title, self.first, self.last
            ));
        }

        let (start, end) = range.split_once('-').unwrap_or((range, range));

        match (self.value(start), self.value(end)) {
            (Some(first), Some(last)) if first <= last => None,
            (Some(_), Some(_)) => Some(format!(
                "the {} range {range:?} must start with the smaller value",
                self.title
            )),
            _ => Some(self.expected()),
        }
    }

    fn value(&self, text: &str) -> Option<usize> {
        let of_a_name = self
            .names
            .iter()
            .position(|name| text.eq_ignore_ascii_case(name))
            .map(|position| position + self.first);

        of_a_name
            .or_else(|| number(text))
            .filter(|value| (self.first..=self.last).contains(value))
    }

    fn expected(&self) -> String {
        let Self {
            title,
            first,
            last,
            names,
        } = self;
        let names = match names {
            [first, .., last] => format!(" or {first} to {last}"),
            _ => String::new(),
        };

        format!("the {title} must be {first} to {last}{names}")
    }
}

fn number(text: &str) -> Option<usize> {
    let is_a_number = !text.is_empty() && text.bytes().all(|letter| letter.is_ascii_digit());

    is_a_number.then(|| text.parse().ok()).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_schedule_that_cron_accepts_has_no_mistake() {
        for schedule in [
            "0 3 * * *",
            "*/5 0-23/2 1,15 jan-Mar MON-fri",
            "59 23 31 12 7",
            "@daily",
            "@reboot",
        ] {
            assert_eq!(mistake_in_schedule(schedule), None, "{schedule}");
        }
    }

    #[test]
    fn a_wrong_schedule_gets_its_reason() {
        let fields = "expected 5 fields with one space between them, for example \"0 3 * * *\", or one of @daily, @hourly, @monthly, @reboot, @weekly, @yearly";

        for (schedule, reason) in [
            ("", fields),
            ("every day", fields),
            ("0  3 * * *", fields),
            ("0 3 * * * *", fields),
            ("@often", fields),
            ("60 3 * * *", "the minute must be 0 to 59"),
            ("0 25 * * *", "the hour must be 0 to 23"),
            ("0 3 0 * *", "the day must be 1 to 31"),
            ("0 3 * foo *", "the month must be 1 to 12 or jan to dec"),
            ("0 3 * * 8", "the weekday must be 0 to 7 or sun to sat"),
            ("0 3 * * %", "the weekday must be 0 to 7 or sun to sat"),
            ("0 3\n* * * *", "the hour must be 0 to 23"),
            (
                "*/0 3 * * *",
                "the step \"0\" of the minute must be a number above 0",
            ),
            (
                "5/10 3 * * *",
                "the step of the minute needs a range, for example 0-59/2",
            ),
            ("+5 3 * * *", "the minute must be 0 to 59"),
            (
                "0 5-3 * * *",
                "the hour range \"5-3\" must start with the smaller value",
            ),
        ] {
            let mistake = mistake_in_schedule(schedule);

            assert_eq!(
                mistake,
                Some(format!("invalid schedule {schedule:?}, {reason}"))
            );
        }
    }
}
