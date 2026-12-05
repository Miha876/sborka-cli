use clap::ValueEnum;

/// Supported interface languages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, ValueEnum)]
pub enum Lang {
    /// Русский (по умолчанию)
    #[default]
    Ru,
    /// English
    En,
}

impl Lang {
    /// Returns Russian or English text depending on the active language.
    #[inline]
    pub fn t<'a>(self, ru: &'a str, en: &'a str) -> &'a str {
        match self {
            Lang::Ru => ru,
            Lang::En => en,
        }
    }
}
