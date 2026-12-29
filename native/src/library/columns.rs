use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Column {
    Track,
    Bpm,
    Key,
    Length,
    Artist,
    Album,
    Plays,
    Type,
    Rating,
    Comment,
    Genre,
    Year,
    Added,
}

impl Column {
    pub const OPTIONAL: [Self; 12] = [
        Self::Bpm,
        Self::Key,
        Self::Length,
        Self::Artist,
        Self::Album,
        Self::Plays,
        Self::Type,
        Self::Rating,
        Self::Comment,
        Self::Genre,
        Self::Year,
        Self::Added,
    ];
}

// Track and its preview stay fixed. Only the ordered optional fields are saved.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Vec<Column>")]
pub struct Columns(Vec<Column>);

impl Default for Columns {
    fn default() -> Self {
        Self(Self::DEFAULT.to_vec())
    }
}

impl TryFrom<Vec<Column>> for Columns {
    type Error = &'static str;

    fn try_from(columns: Vec<Column>) -> Result<Self, Self::Error> {
        for (i, column) in columns.iter().enumerate() {
            if *column == Column::Track || columns[..i].contains(column) {
                return Err("Library columns must be distinct optional fields");
            }
        }
        Ok(Self(columns))
    }
}

impl Columns {
    const DEFAULT: [Column; 3] = [Column::Bpm, Column::Key, Column::Length];

    pub(super) fn is_default(&self) -> bool {
        self.0 == Self::DEFAULT
    }

    pub fn visible(&self) -> &[Column] {
        &self.0
    }

    pub fn contains(&self, column: Column) -> bool {
        column == Column::Track || self.0.contains(&column)
    }

    pub fn set_visible(&mut self, column: Column, visible: bool) -> bool {
        if column == Column::Track || self.contains(column) == visible {
            return false;
        }
        if visible {
            self.0.push(column);
        } else {
            self.0.retain(|&c| c != column);
        }
        true
    }

    pub fn move_by(&mut self, column: Column, offset: isize) -> bool {
        let Some(from) = self.0.iter().position(|&c| c == column) else {
            return false;
        };
        let Some(to) = from.checked_add_signed(offset) else {
            return false;
        };
        if to == from || to >= self.0.len() {
            return false;
        }
        self.0.remove(from);
        self.0.insert(to, column);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{super::Library, Column::*};

    #[test]
    fn column_preferences_survive_backup_and_reject_invalid_order() -> Result<(), String> {
        let root = std::env::temp_dir().join(format!("openplay-columns-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let file = root.join("columns.json");
        std::fs::write(&file, r#"{"version":1,"rows":[]}"#).unwrap();
        let mut library = Library::open(Some(file.clone()))?;
        assert_eq!(library.columns.visible(), &[Bpm, Key, Length]);
        assert!(!library.columns.set_visible(Track, false));
        assert!(library.columns.set_visible(Key, false));
        assert!(library.columns.set_visible(Album, true));
        assert!(library.columns.move_by(Album, -2));
        assert!(!library.columns.move_by(Album, -1));
        for field in [Comment, Genre, Year, Added] {
            assert!(library.columns.set_visible(field, true));
        }
        library.save()?;
        let restored = Library::read_backup(&file)?;
        assert_eq!(
            restored.columns.visible(),
            &[Album, Bpm, Length, Comment, Genre, Year, Added]
        );
        for bad in [r#"["bpm","bpm"]"#, r#"["track"]"#, r#"["unknown"]"#, "null"] {
            std::fs::write(
                &file,
                format!(r#"{{"version":1,"rows":[],"columns":{bad}}}"#),
            )
            .unwrap();
            assert!(Library::read_backup(&file).is_err());
        }
        std::fs::remove_dir_all(root).unwrap();
        Ok(())
    }
}
