//! What the grid shows: a scope from the sidebar plus search text and filters.
//! Smart collections store a [`Filter`] as JSON.

use serde::{Deserialize, Serialize};

use crate::{GroupId, Kind, SetId, SmartId, Style, TagId};

/// The sidebar row the grid is showing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Scope {
    #[default]
    All,
    Recent,
    Trash,
    Set(SetId),
    Group(GroupId),
    Tag(TagId),
    Smart(SmartId),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SizeRange {
    #[default]
    Any,
    /// Up to 16 px.
    Small,
    /// 17–32 px.
    Medium,
    /// Over 32 px.
    Large,
}

impl SizeRange {
    pub const ALL: [Self; 4] = [Self::Any, Self::Small, Self::Medium, Self::Large];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Any => "Any Size",
            Self::Small => "16 px and Under",
            Self::Medium => "17–32 px",
            Self::Large => "Over 32 px",
        }
    }

    pub(crate) const fn bounds(self) -> Option<(f64, f64)> {
        match self {
            Self::Any => None,
            Self::Small => Some((0.0, 16.0)),
            Self::Medium => Some((16.0001, 32.0)),
            Self::Large => Some((32.0001, f64::MAX)),
        }
    }
}

/// Search text plus filters. Empty fields don't filter.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Filter {
    pub text: String,
    pub sets: Vec<SetId>,
    #[serde(with = "kinds")]
    pub kinds: Vec<Kind>,
    #[serde(with = "styles")]
    pub styles: Vec<Style>,
    pub tags: Vec<TagId>,
    pub size: SizeRange,
}

impl Filter {
    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty() && self.sets.is_empty() && self.kinds.is_empty() && self.styles.is_empty() && self.tags.is_empty() && self.size == SizeRange::Any
    }

    /// Filters other than the search text, for the filter button's badge.
    pub fn active_count(&self) -> usize {
        usize::from(!self.sets.is_empty()) + usize::from(!self.kinds.is_empty()) + usize::from(!self.styles.is_empty()) + usize::from(!self.tags.is_empty()) + usize::from(self.size != SizeRange::Any)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{}".into())
    }

    pub fn from_json(s: &str) -> Self {
        serde_json::from_str(s).unwrap_or_default()
    }

    /// Combines a smart collection's saved filter with what the user typed on top.
    pub fn merged(&self, extra: &Self) -> Self {
        let text = match (self.text.trim().is_empty(), extra.text.trim().is_empty()) {
            (true, _) => extra.text.clone(),
            (false, true) => self.text.clone(),
            (false, false) => format!("{} {}", self.text, extra.text),
        };
        let pick = |a: &Vec<i64>, b: &Vec<i64>| if b.is_empty() { a.clone() } else { b.clone() };
        Self {
            text,
            sets: pick(&self.sets, &extra.sets),
            kinds: if extra.kinds.is_empty() { self.kinds.clone() } else { extra.kinds.clone() },
            styles: if extra.styles.is_empty() { self.styles.clone() } else { extra.styles.clone() },
            tags: pick(&self.tags, &extra.tags),
            size: if extra.size == SizeRange::Any { self.size } else { extra.size },
        }
    }
}

mod kinds {
    use serde::{Deserialize, Deserializer, Serializer};

    use crate::Kind;

    pub fn serialize<S: Serializer>(v: &[Kind], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(v.iter().map(|k| k.as_str()))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Kind>, D::Error> {
        Ok(Vec::<String>::deserialize(d)?.iter().filter_map(|s| Kind::parse(s)).collect())
    }
}

mod styles {
    use serde::{Deserialize, Deserializer, Serializer};

    use crate::Style;

    pub fn serialize<S: Serializer>(v: &[Style], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(v.iter().map(|k| k.as_str()))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Style>, D::Error> {
        Ok(Vec::<String>::deserialize(d)?.iter().filter_map(|s| Style::parse(s)).collect())
    }
}
