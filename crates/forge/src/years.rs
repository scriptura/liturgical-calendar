//! Domaine temporel et plage de compilation (ADR-018).
//!
//! Trois notions distinctes :
//!
//! - **domaine** du corpus : [`MIN_SUPPORTED_YEAR`]..=[`MAX_CORPUS_YEAR`], seul
//!   domaine où une année peut être déclarée ou calculée ;
//! - **défaut** : [`DEFAULT_START_YEAR`]..=[`DEFAULT_END_YEAR`] ;
//! - **plage effective** d'une compilation : [`YearRange`].

use std::fmt;

/// Première année déclarable et compilable.
pub const MIN_SUPPORTED_YEAR: u16 = 1969;
/// Début de la plage par défaut.
pub const DEFAULT_START_YEAR: u16 = 1969;
/// Fin de la plage par défaut.
pub const DEFAULT_END_YEAR: u16 = 2399;
/// Dernière année déclarable et calculable (dates à quatre chiffres). Un
/// historique ouvert (`to` absent sur la dernière entrée) porte cette borne.
pub const MAX_CORPUS_YEAR: u16 = 9999;
/// Dernière borne terminale d'une compilation : l'année suivante doit rester
/// calculable (année de garde).
pub const MAX_END_YEAR: u16 = MAX_CORPUS_YEAR - 1;

/// Plage d'années sérialisée dans les artefacts, bornes incluses.
///
/// Invariant : `MIN_SUPPORTED_YEAR <= from <= to <= MAX_END_YEAR`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct YearRange {
    from: u16,
    to: u16,
}

/// Violation de l'invariant de [`YearRange`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum YearRangeError {
    BeforeMinimum { from: u16 },
    AfterMaximum { to: u16 },
    Inverted { from: u16, to: u16 },
}

impl fmt::Display for YearRangeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::BeforeMinimum { from } => write!(
                f,
                "année de début {from} antérieure à la limite {MIN_SUPPORTED_YEAR}"
            ),
            Self::AfterMaximum { to } => write!(
                f,
                "année de fin {to} postérieure à la limite {MAX_END_YEAR}"
            ),
            Self::Inverted { from, to } => {
                write!(f, "année de fin {to} antérieure à l'année de début {from}")
            }
        }
    }
}

impl std::error::Error for YearRangeError {}

impl YearRange {
    /// Plage par défaut.
    pub const DEFAULT: Self = Self {
        from: DEFAULT_START_YEAR,
        to: DEFAULT_END_YEAR,
    };

    pub fn new(from: u16, to: u16) -> Result<Self, YearRangeError> {
        if from < MIN_SUPPORTED_YEAR {
            Err(YearRangeError::BeforeMinimum { from })
        } else if to > MAX_END_YEAR {
            Err(YearRangeError::AfterMaximum { to })
        } else if to < from {
            Err(YearRangeError::Inverted { from, to })
        } else {
            Ok(Self { from, to })
        }
    }

    pub fn from_year(self) -> u16 {
        self.from
    }

    pub fn to_year(self) -> u16 {
        self.to
    }

    /// Année calculée après la plage, jamais sérialisée.
    pub fn guard_year(self) -> u16 {
        self.to + 1
    }

    /// Nombre d'années sérialisées (au moins 1).
    pub fn year_count(self) -> u16 {
        self.to - self.from + 1
    }

    /// Années sérialisées, croissantes.
    pub fn years(self) -> std::ops::RangeInclusive<u16> {
        self.from..=self.to
    }

    /// Intersection avec `[from, to]` ; `None` si disjoints.
    pub fn intersect(self, from: u16, to: u16) -> Option<(u16, u16)> {
        let (from, to) = (from.max(self.from), to.min(self.to));
        (from <= to).then_some((from, to))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invariants_are_checked_at_construction() {
        assert_eq!(
            YearRange::new(1968, 2000),
            Err(YearRangeError::BeforeMinimum { from: 1968 })
        );
        assert_eq!(
            YearRange::new(1969, MAX_END_YEAR + 1),
            Err(YearRangeError::AfterMaximum { to: 9999 })
        );
        assert_eq!(
            YearRange::new(1969, u16::MAX),
            Err(YearRangeError::AfterMaximum { to: u16::MAX })
        );
        assert_eq!(
            YearRange::new(2000, 1999),
            Err(YearRangeError::Inverted {
                from: 2000,
                to: 1999
            })
        );
        let last = YearRange::new(MAX_END_YEAR, MAX_END_YEAR).unwrap();
        assert_eq!((last.year_count(), last.guard_year()), (1, MAX_CORPUS_YEAR));
    }

    #[test]
    fn default_and_intersection() {
        assert_eq!(YearRange::new(1969, 2399), Ok(YearRange::DEFAULT));
        assert_eq!(YearRange::DEFAULT.year_count(), 431);
        let r = YearRange::new(1990, 2030).unwrap();
        assert_eq!(r.intersect(1969, MAX_CORPUS_YEAR), Some((1990, 2030)));
        assert_eq!(r.intersect(2000, 2010), Some((2000, 2010)));
        assert_eq!(r.intersect(1969, 1989), None);
        assert_eq!(r.intersect(2031, 9999), None);
    }
}
