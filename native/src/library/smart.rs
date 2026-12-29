use super::Row;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

pub const MAX_RULES: usize = 64;
pub const MAX_VALUE: usize = 512;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Smart {
    pub live: bool,
    pub any: bool,
    pub rules: Vec<Rule>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub field: Field,
    pub op: Operator,
    pub value: String,
}

impl Default for Smart {
    fn default() -> Self {
        Self {
            live: true,
            any: false,
            rules: vec![Rule::default()],
        }
    }
}

impl Default for Rule {
    fn default() -> Self {
        Self {
            field: Field::Bpm,
            op: Operator::AtLeast,
            value: "124".into(),
        }
    }
}

// Keep the editor's choices and labels exhaustive as the native library gains fields.
macro_rules! choices {
    ($name:ident { $($item:ident => $label:literal),+ $(,)? }) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum $name { $($item),+ }

        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$item),+];

            pub fn label(self) -> &'static str {
                match self { $(Self::$item => $label),+ }
            }
        }
    };
}

choices!(Field {
    Added => "Added (date)",
    Album => "Album",
    Artist => "Artist",
    Bpm => "BPM",
    Comment => "Comment",
    Composer => "Composer",
    Plays => "DJ Playcount",
    Filename => "Filename",
    Genre => "Genre",
    Grouping => "Grouping",
    Key => "Key",
    Label => "Label",
    Rating => "Rating",
    RatingEmoji => "Rating Emoji",
    Whitelabel => "Whitelabel",
    Remixer => "Remixer",
    Title => "Song",
    Year => "Year",
    Length => "Length (s)",
    Type => "File type",
    Loudness => "Loudness (LUFS)",
    Peak => "Sample peak (dBFS)",
});

choices!(Operator {
    Contains => "contains",
    Is => "is",
    DoesNotContain => "does not contain",
    IsNot => "is not",
    GreaterThan => "greater than",
    LessThan => "less than",
    AtLeast => "at least",
    AtMost => "at most",
});

fn number(value: &str) -> Option<f64> {
    value.trim().parse::<f64>().ok().filter(|n| n.is_finite())
}

impl Operator {
    pub fn numeric(self) -> bool {
        matches!(
            self,
            Self::GreaterThan | Self::LessThan | Self::AtLeast | Self::AtMost
        )
    }
}

pub(super) fn valid_date(value: &str) -> bool {
    value.len() == 10
        && value
            .parse::<chrono::NaiveDate>()
            .is_ok_and(|d| d.to_string() == value)
}

impl Smart {
    pub fn validate(&self) -> Result<(), String> {
        if !(1..=MAX_RULES).contains(&self.rules.len()) {
            return Err(format!("A smart crate needs 1–{MAX_RULES} rules."));
        }
        for (i, rule) in self.rules.iter().enumerate() {
            let n = i + 1;
            if !crate::media::tags::Tags::valid_field(&rule.value) {
                return Err(format!(
                    "Rule {n} needs a single line of up to {MAX_VALUE} characters."
                ));
            }
            match rule.op {
                Operator::Is | Operator::IsNot => {}
                Operator::Contains | Operator::DoesNotContain => {
                    if rule.value.trim().is_empty() {
                        return Err(format!("Enter text for rule {n}."));
                    }
                }
                _ if rule.field == Field::Added => {
                    if !valid_date(&rule.value) {
                        return Err(format!("Use YYYY-MM-DD for rule {n}."));
                    }
                }
                _ if number(&rule.value).is_none() => {
                    return Err(format!("Enter a number for rule {n}."));
                }
                _ => {}
            }
        }
        Ok(())
    }

    pub fn matches(&self, row: &Row) -> bool {
        if self.any {
            self.rules.iter().any(|rule| rule.matches(row))
        } else {
            !self.rules.is_empty() && self.rules.iter().all(|rule| rule.matches(row))
        }
    }
}

enum Value<'a> {
    Text(Cow<'a, str>),
    Numeric(Option<f64>),
}

impl Field {
    pub fn numeric(self) -> bool {
        matches!(
            self,
            Self::Bpm
                | Self::Rating
                | Self::Plays
                | Self::Length
                | Self::Year
                | Self::Loudness
                | Self::Peak
        )
    }
    fn read(self, row: &Row) -> Value<'_> {
        use Value::{Numeric, Text};
        match self {
            Self::Added => Text(row.added.as_deref().unwrap_or_default().into()),
            Self::RatingEmoji => Text(row.tags.rating_emoji.as_str().into()),
            Self::Whitelabel => Text(row.tags.whitelabel.as_str().into()),
            Self::Genre => Text(row.tags.genre().into()),
            Self::Grouping => Text(row.tags.grouping.as_str().into()),
            Self::Composer => Text(row.tags.composer.as_str().into()),
            Self::Label => Text(row.tags.label.as_str().into()),
            Self::Remixer => Text(row.tags.remixer.as_str().into()),
            Self::Year => Numeric(row.tags.year.map(f64::from)),
            Self::Title if row.tags.title().is_empty() => {
                Text(row.path.file_stem().unwrap_or_default().to_string_lossy())
            }
            Self::Title => Text(row.tags.title().into()),
            Self::Artist => Text(row.tags.artist().into()),
            Self::Album => Text(row.tags.album().into()),
            Self::Comment => Text(row.tags.comment.as_str().into()),
            Self::Filename => Text(row.path.file_name().unwrap_or_default().to_string_lossy()),
            Self::Type => Text(row.path.extension().unwrap_or_default().to_string_lossy()),
            Self::Key => Text(row.key.as_deref().unwrap_or_default().into()),
            Self::Bpm => Numeric(row.timing.fixed.or(row.bpm)),
            Self::Plays => Numeric(Some(row.plays as f64)),
            Self::Rating => Numeric(row.tags.rating.map(f64::from)),
            Self::Length => Numeric((row.seconds > 0.).then_some(row.seconds)),
            Self::Loudness => Numeric(row.level.and_then(|l| l.lufs)),
            Self::Peak => Numeric(
                row.level
                    .filter(|l| l.peak > 0.)
                    .map(|l| 20. * f64::from(l.peak).log10()),
            ),
        }
    }
}

impl Operator {
    fn compare<T: PartialOrd>(self, a: T, b: T) -> bool {
        match self {
            Self::GreaterThan => a > b,
            Self::LessThan => a < b,
            Self::AtLeast => a >= b,
            Self::AtMost => a <= b,
            _ => unreachable!(),
        }
    }
}

impl Rule {
    fn matches(&self, row: &Row) -> bool {
        use Operator::*;
        let value = self.field.read(row);
        match self.op {
            Contains | DoesNotContain | Is | IsNot => {
                let text = match value {
                    Value::Text(s) => s.to_lowercase(),
                    Value::Numeric(n) => n.map(|v| v.to_string()).unwrap_or_default(),
                };
                let expected = self.value.to_lowercase();
                if matches!(self.op, Contains | DoesNotContain) {
                    text.contains(&expected) == (self.op == Contains)
                } else {
                    (text == expected) == (self.op == Is)
                }
            }
            op if self.field == Field::Added => {
                // Both the row and saved rule use validated fixed-width ISO dates.
                row.added
                    .as_deref()
                    .is_some_and(|date| op.compare(date, self.value.as_str()))
            }
            op => {
                // Ordered comparisons skip unknown values and avoid formatting numeric columns.
                let current = match value {
                    Value::Text(s) => number(&s),
                    Value::Numeric(n) => n,
                };
                let (Some(a), Some(b)) = (current, number(&self.value)) else {
                    return false;
                };
                op.compare(a, b)
            }
        }
    }
}

#[cfg(test)]
mod tests;
