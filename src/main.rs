//! kiokurs — a small spaced-repetition (SM-2) learning tool.
//!
//! The code is layered bottom-up:
//! - [`lang`]: ISO-639 language codes.
//! - [`cards`]: card kinds ([`cards::FillGap`], [`cards::LetterGap`],
//!   [`cards::Separator`], [`cards::Translation`]) behind the [`cards::Card`] trait.
//! - [`sm2`]: pure SuperMemo-2 scheduling math ([`sm2::Quality`], [`sm2::Scheduling`]).
//! - [`nota`]: a card plus its schedule and deck.
//! - [`database`]: SQLite persistence for notas.
//! - [`cli_api`]: the command-line surface (`tui`, `create`, `add`, `list`, `due`).
//! - [`tui_api`]: the interactive terminal interface.

/// Learning languages.
pub mod lang {
    use strum_macros::{Display, EnumString};

    /// ISO-639 language code (the common subset).
    #[derive(Clone, Debug, Display, EnumString)]
    #[strum(ascii_case_insensitive)]
    #[rustfmt::skip]
    pub enum LangIso {
        AA, AB, AE, AF, AK, AM, AN, AR, AS, AV,
        AY, AZ, BA, BE, BG, BI, BM, BN, BO, BR,
        BS, CA, CE, CH, CO, CR, CS, CU, CV, CY,
        DA, DE, DV, DZ, EE, EL, EN, EO, ES, ET,
        EU, FA, FF, FI, FJ, FO, FR, FY, GA, GD,
        GL, GN, GU, GV, HA, HE, HI, HO, HR, HT,
        HU, HY, HZ, IA, ID, IE, IG, II, IK, IO,
        IS, IT, IU, JA, JV, KA, KG, KI, KJ, KK,
        KL, KM, KN, KO, KR, KS, KU, KV, KW, KY,
        LA, LB, LG, LI, LN, LO, LT, LU, LV, MG,
        MH, MI, MK, ML, MN, MR, MS, MT, MY, NA,
        NB, ND, NE, NG, NL, NN, NO, NR, NV, NY,
        OC, OJ, OM, OR, OS, PA, PI, PL, PS, PT,
        QU, RM, RN, RO, RU, RW, SA, SC, SD, SE,
        SG, SI, SK, SL, SM, SN, SO, SQ, SR, SS,
        ST, SU, SV, SW, TA, TE, TG, TH, TI, TK,
        TL, TN, TO, TR, TS, TT, TW, TY, UG, UK,
        UR, UZ, VE, VI, VO, WA, WO, XH, YI, YO,
        ZA, ZH, ZU,
    }
}

/// Cards logic
pub mod cards {
    use super::lang::LangIso;
    use unicode_segmentation::UnicodeSegmentation;

    /// Whether a submitted answer was right or wrong
    #[derive(Clone, Copy, PartialEq, Eq)]
    pub enum Correctness {
        Right,
        Wrong,
    }

    /// State of a card/note
    #[derive(Clone, Copy, PartialEq, Eq)]
    pub enum CardStatus {
        Unsolved,
        /// Solved with the recorded correctness of the answer
        Solved(Correctness),
    }

    /// Unified trait for cards
    pub trait Card {
        /// Text to render for this card in the given state
        fn display_content(&self, status: CardStatus) -> String;

        /// Returns true when `query` is an accepted answer for this card
        fn check_answer(&self, query: &str) -> bool;

        /// The canonical answer a user is expected to type
        fn answer(&self) -> String;
    }

    /// A word with selected graphemes hidden as gaps
    #[derive(Clone)]
    pub struct FillGap {
        /// Word to learn
        word: String,
        /// Grapheme indexes hidden while unsolved
        gaps: Vec<usize>,
    }

    impl FillGap {
        pub fn new(word: String, gaps: Vec<usize>) -> Self {
            Self { word, gaps }
        }

        /// Number of grapheme clusters in the word
        fn grapheme_len(&self) -> usize {
            self.word.graphemes(true).count()
        }

        /// Gap positions that point past the end of the word
        fn out_of_range_gaps(&self) -> Vec<usize> {
            let len = self.grapheme_len();
            self.gaps.iter().copied().filter(|&g| g >= len).collect()
        }
    }

    impl Card for FillGap {
        fn display_content(&self, status: CardStatus) -> String {
            match status {
                // Solved (right or wrong) reveals the full word
                CardStatus::Solved(_) => self.word.clone(),
                CardStatus::Unsolved => {
                    // Replace every gap grapheme with a placeholder
                    let graphemes: Vec<&str> = self.word.graphemes(true).collect();
                    let mut unsolved: Vec<&str> = vec![];
                    for (i, g) in graphemes.into_iter().enumerate() {
                        unsolved.push(if self.gaps.contains(&i) { ".." } else { g })
                    }
                    unsolved.join("")
                }
            }
        }

        fn check_answer(&self, query: &str) -> bool {
            // The answer is the whole composed word
            query == self.word
        }

        fn answer(&self) -> String {
            // The answer is the whole composed word
            self.word.clone()
        }
    }

    /// A word with one or two adjacent graphemes hidden as a single blank.
    ///
    /// The prompt shows the alternatives, e.g. `а(л/лл)егория`, so the learner
    /// has to decide whether the word has one or two letters. As with fill-gap,
    /// the answer is the whole word.
    #[derive(Clone)]
    pub struct LetterGap {
        /// Word to learn
        word: String,
        /// Grapheme index where the hidden span starts
        start: usize,
        /// Number of hidden graphemes (1 or 2)
        len: usize,
    }

    impl LetterGap {
        pub fn new(word: String, start: usize, len: usize) -> Self {
            Self { word, start, len }
        }

        /// Number of grapheme clusters in the word
        fn grapheme_len(&self) -> usize {
            self.word.graphemes(true).count()
        }

        /// Hidden graphemes, as strings
        fn missing_graphemes(&self) -> Vec<&str> {
            self.word
                .graphemes(true)
                .skip(self.start)
                .take(self.len)
                .collect()
        }

        /// The exact text hidden by the gap
        fn missing(&self) -> String {
            self.missing_graphemes().concat()
        }

        /// The blank as shown to the learner, e.g. `л/лл`.
        ///
        /// A one-letter blank still offers the doubled variant, so the prompt
        /// does not reveal how many letters are actually hidden.
        pub fn blank_notation(&self) -> String {
            match self.missing_graphemes().as_slice() {
                [] => String::new(),
                [a] => format!("{a}/{a}{a}"),
                [a, b] => format!("{a}/{a}{b}"),
                _ => self.missing(),
            }
        }

        /// Why this card cannot be stored, if it is malformed
        fn validation_error(&self) -> Option<String> {
            if self.len == 0 || self.len > 2 {
                return Some(format!("gap length must be 1 or 2, got {}", self.len));
            }
            if self.start + self.len > self.grapheme_len() {
                return Some(format!(
                    "gap {}..{} is out of range for `{}` ({} graphemes)",
                    self.start,
                    self.start + self.len,
                    self.word,
                    self.grapheme_len(),
                ));
            }
            None
        }
    }

    impl Card for LetterGap {
        fn display_content(&self, status: CardStatus) -> String {
            match status {
                // Solved (right or wrong) reveals the full word
                CardStatus::Solved(_) => self.word.clone(),
                CardStatus::Unsolved => {
                    let graphemes: Vec<&str> = self.word.graphemes(true).collect();
                    let mut unsolved = String::new();
                    let mut i = 0;
                    while i < graphemes.len() {
                        if i == self.start {
                            // Insert one parenthesised choice for the whole span
                            // instead of one placeholder per hidden grapheme.
                            unsolved.push('(');
                            unsolved.push_str(&self.blank_notation());
                            unsolved.push(')');
                            i += self.len;
                        } else {
                            unsolved.push_str(graphemes[i]);
                            i += 1;
                        }
                    }
                    unsolved
                }
            }
        }

        fn check_answer(&self, query: &str) -> bool {
            // Like fill-gap, the answer is the whole composed word.
            query == self.word
        }

        fn answer(&self) -> String {
            // The whole word is what the user is expected to type.
            self.word.clone()
        }
    }

    /// A word or phrase whose separator is hidden: joined, space, or hyphen.
    ///
    /// The prompt replaces the separator with `?` (e.g. `сколько?нибудь`,
    /// `в?виде`, `в?конец`); the answer is the full correct form.
    #[derive(Clone)]
    pub struct Separator {
        /// Correct full form, including any space or hyphen
        answer: String,
        /// Grapheme index of the separator (or of the join boundary)
        split: usize,
    }

    impl Separator {
        pub fn new(answer: String, split: usize) -> Self {
            Self { answer, split }
        }

        fn grapheme_len(&self) -> usize {
            self.answer.graphemes(true).count()
        }

        /// The prompt with the separator replaced by `?`
        fn prompt(&self) -> String {
            let graphemes: Vec<&str> = self.answer.graphemes(true).collect();
            let mut prompt = String::new();
            for (i, grapheme) in graphemes.iter().enumerate() {
                if i == self.split {
                    prompt.push('?');
                    // A real space or hyphen at the split point is replaced.
                    if *grapheme == " " || *grapheme == "-" {
                        continue;
                    }
                }
                prompt.push_str(grapheme);
            }
            if self.split >= graphemes.len() {
                prompt.push('?');
            }
            prompt
        }

        fn validation_error(&self) -> Option<String> {
            if self.answer.trim().is_empty() {
                return Some("the answer must not be empty".into());
            }
            let len = self.grapheme_len();
            if len < 2 {
                return Some("the answer needs at least two graphemes".into());
            }
            if self.split == 0 || self.split >= len {
                return Some(format!(
                    "split must be between 1 and {} for `{}` ({} graphemes), got {}",
                    len - 1,
                    self.answer,
                    len,
                    self.split,
                ));
            }
            None
        }
    }

    impl Card for Separator {
        fn display_content(&self, status: CardStatus) -> String {
            match status {
                CardStatus::Solved(_) => self.answer.clone(),
                CardStatus::Unsolved => self.prompt(),
            }
        }

        fn check_answer(&self, query: &str) -> bool {
            // Like fill-gap, the answer is the complete correct form.
            query == self.answer
        }

        fn answer(&self) -> String {
            self.answer.clone()
        }
    }

    /// Card for learning languages (foreign words)
    #[derive(Clone)]
    pub struct Translation {
        /// Lang of `source_word`
        source_lang: LangIso,
        /// Word to translate from (shown as the prompt)
        source_word: String,
        /// Lang of `target_word`
        target_lang: LangIso,
        /// Word to translate to (the answer you type)
        target_word: String,
    }

    impl Translation {
        pub fn new(
            source_lang: LangIso,
            source_word: String,
            target_lang: LangIso,
            target_word: String,
        ) -> Self {
            Self {
                source_lang,
                source_word,
                target_lang,
                target_word,
            }
        }
    }

    impl Card for Translation {
        fn display_content(&self, status: CardStatus) -> String {
            match status {
                // Prompt: the source word, asking for the target language
                CardStatus::Unsolved => format!(
                    "Translate `{}` from {} to {}",
                    self.source_word, self.source_lang, self.target_lang,
                ),
                // Solved (right or wrong) reveals the answer
                CardStatus::Solved(_) => format!(
                    "`{}` in {} is `{}`",
                    self.source_word, self.source_lang, self.target_word,
                ),
            }
        }

        fn check_answer(&self, query: &str) -> bool {
            // The answer to type is the target word
            query.trim() == self.target_word
        }

        fn answer(&self) -> String {
            self.target_word.clone()
        }
    }

    /// Concrete card kind; the persistable variant of the `Card` trait.
    /// Used as the content of a `Nota` and (de)serialized into SQLite columns.
    #[derive(Clone)]
    pub enum CardKind {
        FillGap(FillGap),
        LetterGap(LetterGap),
        Separator(Separator),
        Translation(Translation),
    }

    /// Flat column view of a card, used for SQLite round-tripping.
    #[derive(Default)]
    pub struct CardColumns {
        /// Card kind as a string:
        /// "fill_gap" | "letter_gap" | "separator" | "translation"
        pub kind: String,
        pub word: Option<String>,
        pub gaps: Option<String>,
        pub gap_start: Option<i64>,
        pub gap_len: Option<i64>,
        /// Separator/join index for `separator` cards
        pub split_at: Option<i64>,
        pub source_lang: Option<String>,
        pub target_lang: Option<String>,
        pub source_word: Option<String>,
        pub target_word: Option<String>,
    }

    impl CardKind {
        /// Stable identifier used by the database `kind` column
        pub fn kind_str(&self) -> &'static str {
            match self {
                CardKind::FillGap(_) => "fill_gap",
                CardKind::LetterGap(_) => "letter_gap",
                CardKind::Separator(_) => "separator",
                CardKind::Translation(_) => "translation",
            }
        }

        /// Reject malformed cards (bad positions, spans, or separator splits)
        pub fn validate(&self) -> Result<(), String> {
            match self {
                CardKind::FillGap(c) => {
                    let bad = c.out_of_range_gaps();
                    if !bad.is_empty() {
                        return Err(format!(
                            "gap position(s) {bad:?} out of range for `{}` ({} graphemes)",
                            c.word,
                            c.grapheme_len(),
                        ));
                    }
                }
                CardKind::LetterGap(c) => {
                    if let Some(err) = c.validation_error() {
                        return Err(err);
                    }
                }
                CardKind::Separator(c) => {
                    if let Some(err) = c.validation_error() {
                        return Err(err);
                    }
                }
                CardKind::Translation(_) => {}
            }
            Ok(())
        }

        /// Serialize the card into flat columns
        pub fn to_columns(&self) -> CardColumns {
            let kind = self.kind_str().to_owned();
            match self {
                CardKind::FillGap(c) => CardColumns {
                    kind,
                    word: Some(c.word.clone()),
                    gaps: Some(
                        c.gaps
                            .iter()
                            .map(|g| g.to_string())
                            .collect::<Vec<_>>()
                            .join(","),
                    ),
                    ..Default::default()
                },
                CardKind::LetterGap(c) => CardColumns {
                    kind,
                    word: Some(c.word.clone()),
                    gap_start: Some(c.start as i64),
                    gap_len: Some(c.len as i64),
                    ..Default::default()
                },
                CardKind::Separator(c) => CardColumns {
                    kind,
                    word: Some(c.answer.clone()),
                    split_at: Some(c.split as i64),
                    ..Default::default()
                },
                CardKind::Translation(c) => CardColumns {
                    kind,
                    source_lang: Some(c.source_lang.to_string()),
                    target_lang: Some(c.target_lang.to_string()),
                    source_word: Some(c.source_word.clone()),
                    target_word: Some(c.target_word.clone()),
                    ..Default::default()
                },
            }
        }

        /// Rebuild a card from flat columns read out of SQLite
        pub fn from_columns(cols: CardColumns) -> Result<Self, String> {
            match cols.kind.as_str() {
                "fill_gap" => {
                    // Gaps are stored as a comma separated list: "0,3,5"
                    let gaps = match cols.gaps.as_deref() {
                        Some(s) if !s.trim().is_empty() => s
                            .split(',')
                            .map(|p| {
                                p.trim()
                                    .parse::<usize>()
                                    .map_err(|e| format!("bad gap `{p}`: {e}"))
                            })
                            .collect::<Result<Vec<_>, _>>()?,
                        _ => Vec::new(),
                    };
                    Ok(CardKind::FillGap(FillGap::new(
                        cols.word.unwrap_or_default(),
                        gaps,
                    )))
                }
                "letter_gap" => Ok(CardKind::LetterGap(LetterGap::new(
                    cols.word.unwrap_or_default(),
                    cols.gap_start.unwrap_or(0).max(0) as usize,
                    cols.gap_len.unwrap_or(1).max(0) as usize,
                ))),
                "separator" => Ok(CardKind::Separator(Separator::new(
                    cols.word.unwrap_or_default(),
                    cols.split_at.unwrap_or(0).max(0) as usize,
                ))),
                "translation" => {
                    let source_lang = parse_lang(cols.source_lang.as_deref())?;
                    let target_lang = parse_lang(cols.target_lang.as_deref())?;
                    Ok(CardKind::Translation(Translation::new(
                        source_lang,
                        cols.source_word.unwrap_or_default(),
                        target_lang,
                        cols.target_word.unwrap_or_default(),
                    )))
                }
                other => Err(format!("unknown card kind `{other}`")),
            }
        }
    }

    impl Card for CardKind {
        fn display_content(&self, status: CardStatus) -> String {
            match self {
                CardKind::FillGap(c) => c.display_content(status),
                CardKind::LetterGap(c) => c.display_content(status),
                CardKind::Separator(c) => c.display_content(status),
                CardKind::Translation(c) => c.display_content(status),
            }
        }

        fn check_answer(&self, query: &str) -> bool {
            match self {
                CardKind::FillGap(c) => c.check_answer(query),
                CardKind::LetterGap(c) => c.check_answer(query),
                CardKind::Separator(c) => c.check_answer(query),
                CardKind::Translation(c) => c.check_answer(query),
            }
        }

        fn answer(&self) -> String {
            match self {
                CardKind::FillGap(c) => c.answer(),
                CardKind::LetterGap(c) => c.answer(),
                CardKind::Separator(c) => c.answer(),
                CardKind::Translation(c) => c.answer(),
            }
        }
    }

    fn parse_lang(s: Option<&str>) -> Result<LangIso, String> {
        let s = s.ok_or("missing language")?;
        s.parse().map_err(|e| format!("bad language `{s}`: {e}"))
    }
}

/// SM-2 spaced repetition scheduling (pure logic, no storage).
/// Domain shadows: interval (days), repetitions (count) and
/// easiness factor (EF) follow the classic SuperMemo-2 algorithm.
pub mod sm2 {
    use time::{Date, Duration};

    /// Max quality of remembering
    const MAX_Q: u32 = Quality::Perfect as u32;
    /// Minimal easiness factor for card
    /// (less EF causes annoying repeating
    /// with little intervals)
    const MIN_EF: f32 = 1.3;
    /// Default easiness factor for new card
    const DEF_EF: f32 = 2.5;
    /// Minimal increment for EF (even if perfect)
    const MIN_EF_INC: f32 = 0.1;
    /// Linear penalty k
    const LINEAR_PENALTY: f32 = 0.08;
    /// Quadratic penalty k
    const QUAD_PENALTY: f32 = 0.02;

    /// Current date in UTC
    pub fn today() -> Date {
        time::OffsetDateTime::now_utc().date()
    }

    /// Update EF based on answer quality
    pub fn update_ef(ef: f32, q: u32) -> f32 {
        let delta_quality = (MAX_Q - q) as f32;
        let delta_ef = MIN_EF_INC - delta_quality * (LINEAR_PENALTY + delta_quality * QUAD_PENALTY);
        // EF must never fall below MIN_EF, hence the lower bound (max)
        (ef + delta_ef).max(MIN_EF)
    }

    /// Quality of answer.
    /// Used for increasing EF
    #[derive(Clone, Copy, PartialEq, Eq, Debug, strum_macros::Display)]
    pub enum Quality {
        Blackout = 0,
        Mistake = 1,
        Hard = 2,
        Middle = 3,
        Easy = 4,
        Perfect = 5,
    }

    /// Every quality, ordered by their numeric value (index == grade)
    pub const QUALITIES: [Quality; 6] = [
        Quality::Blackout,
        Quality::Mistake,
        Quality::Hard,
        Quality::Middle,
        Quality::Easy,
        Quality::Perfect,
    ];

    /// SM-2 scheduling state for a single nota
    #[derive(Clone, Copy)]
    pub struct Scheduling {
        interval: u32,
        repetitions: u32,
        due_date: Date,
        easiness: f32,
    }

    impl Scheduling {
        /// Fresh scheduling: due today, no repetitions yet
        pub fn new() -> Self {
            Self {
                interval: 0,
                repetitions: 0,
                due_date: today(),
                easiness: DEF_EF,
            }
        }

        /// Restore scheduling state loaded from the database
        pub(crate) fn from_parts(
            interval: u32,
            repetitions: u32,
            due_date: Date,
            easiness: f32,
        ) -> Self {
            Self {
                interval,
                repetitions,
                due_date,
                easiness,
            }
        }

        /// Update the schedule after a graded answer
        pub fn update(&mut self, quality: Quality) {
            let q = quality as u32;
            self.easiness = update_ef(self.easiness, q);

            if q < 3 {
                // Failed recall: restart the sequence, review again tomorrow
                self.repetitions = 0;
                self.interval = 1;
            } else {
                // Canonical SM-2 intervals: 1 day, then 6 days, then grow by EF
                self.repetitions += 1;
                self.interval = match self.repetitions {
                    1 => 1,
                    2 => 6,
                    _ => (self.interval as f32 * self.easiness).round().max(1.0) as u32,
                };
            }

            // Reschedule from the review day, so overdue cards don't stay overdue
            self.due_date = today() + Duration::days(self.interval as i64);
        }

        pub fn interval(&self) -> u32 {
            self.interval
        }

        pub fn repetitions(&self) -> u32 {
            self.repetitions
        }

        pub fn due_date(&self) -> Date {
            self.due_date
        }

        pub fn easiness(&self) -> f32 {
            self.easiness
        }
    }

    impl Default for Scheduling {
        fn default() -> Self {
            Self::new()
        }
    }
}

/// Nota — a single learning unit ("nota bene"), i.e. a card plus its schedule.
pub mod nota {
    use crate::cards::CardKind;
    use crate::sm2::{Quality, Scheduling};

    /// One card, together with its schedule and deck
    #[derive(Clone)]
    pub struct Nota {
        content: CardKind,
        scheduling: Scheduling,
        /// Deck/group this nota belongs to
        group: String,
    }

    impl Nota {
        /// A brand-new nota: due today, perfect easiness, no repetitions
        pub fn new(content: CardKind, group: String) -> Self {
            Self {
                content,
                scheduling: Scheduling::new(),
                group,
            }
        }

        /// Reassemble a nota loaded from the database
        pub(crate) fn from_parts(content: CardKind, scheduling: Scheduling, group: String) -> Self {
            Self {
                content,
                scheduling,
                group,
            }
        }

        /// Grade the answer and advance the schedule
        pub fn update(&mut self, quality: Quality) {
            self.scheduling.update(quality);
        }

        pub fn content(&self) -> &CardKind {
            &self.content
        }

        pub fn group(&self) -> &str {
            &self.group
        }

        pub fn scheduling(&self) -> &Scheduling {
            &self.scheduling
        }
    }
}

/// SQLite persistence layer.
///
/// The database is a single `notas` table; cards are stored as flat columns,
/// dates as Julian-day integers, and the SM-2 state alongside them.
///
/// ```sql
/// CREATE TABLE IF NOT EXISTS notas (
///   id           INTEGER PRIMARY KEY AUTOINCREMENT,
///   kind         TEXT    NOT NULL,               -- 'fill_gap' | 'letter_gap' | 'separator' | 'translation'
///   word         TEXT,                           -- fill_gap / letter_gap / separator
///   gaps         TEXT,                           -- fill_gap: "0,3,5"
///   gap_start    INTEGER,                        -- letter_gap
///   gap_len      INTEGER,                        -- letter_gap: 1 | 2
///   split_at     INTEGER,                        -- separator: grapheme index of the `?`
///   source_lang  TEXT,                           -- translation
///   target_lang  TEXT,                           -- translation
///   source_word  TEXT,                           -- translation
///   target_word  TEXT,                           -- translation
///   group_name   TEXT    NOT NULL DEFAULT 'default',
///   interval     INTEGER NOT NULL DEFAULT 0,
///   repetitions  INTEGER NOT NULL DEFAULT 0,
///   easiness     REAL    NOT NULL DEFAULT 2.5,
///   due_date     INTEGER NOT NULL                -- Julian day
/// );
/// ```
pub mod database {
    use std::path::Path;

    use rusqlite::{Connection, params};
    use time::Date;

    use crate::cards::{CardColumns, CardKind};
    use crate::nota::Nota;
    use crate::sm2::Scheduling;

    /// Per-group card counts for the review menu
    pub struct GroupStats {
        pub name: String,
        /// Cards due on or before the chosen date
        pub due: usize,
        /// All cards in the group
        pub total: usize,
    }

    /// Wrapper around a `rusqlite::Connection` with schema + helpers
    pub struct Database {
        conn: Connection,
    }

    impl Database {
        /// Open (or create) the database at `path` and ensure the schema exists.
        /// Creates parent directories as needed.
        pub fn open(path: &Path) -> rusqlite::Result<Self> {
            if let Some(dir) = path.parent()
                && !dir.as_os_str().is_empty()
            {
                std::fs::create_dir_all(dir).map_err(|e| {
                    rusqlite::Error::SqliteFailure(
                        rusqlite::ffi::Error::new(1),
                        Some(format!("creating {}: {e}", dir.display())),
                    )
                })?;
            }
            let conn = Connection::open(path)?;
            let db = Self { conn };
            db.init_schema()?;
            Ok(db)
        }

        fn init_schema(&self) -> rusqlite::Result<()> {
            self.conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS notas (
                   id           INTEGER PRIMARY KEY AUTOINCREMENT,
                   kind         TEXT    NOT NULL,
                   word         TEXT,
                   gaps         TEXT,
                   gap_start    INTEGER,
                   gap_len      INTEGER,
                   split_at     INTEGER,
                   source_lang  TEXT,
                   target_lang  TEXT,
                   source_word  TEXT,
                   target_word  TEXT,
                   group_name   TEXT    NOT NULL DEFAULT 'default',
                   interval     INTEGER NOT NULL DEFAULT 0,
                   repetitions  INTEGER NOT NULL DEFAULT 0,
                   easiness     REAL    NOT NULL DEFAULT 2.5,
                   due_date     INTEGER NOT NULL
                 );",
            )?;
            // Existing databases predate the letter-gap columns; add them in
            // place so old decks keep working without a manual migration.
            self.ensure_column("notas", "gap_start", "INTEGER")?;
            self.ensure_column("notas", "gap_len", "INTEGER")?;
            self.ensure_column("notas", "split_at", "INTEGER")?;
            Ok(())
        }

        /// Add `column` to `table` when it does not exist yet.
        fn ensure_column(&self, table: &str, column: &str, sql_type: &str) -> rusqlite::Result<()> {
            let mut stmt = self.conn.prepare(&format!("PRAGMA table_info({table})"))?;
            let exists = stmt
                .query_map([], |row| row.get::<_, String>(1))?
                .collect::<rusqlite::Result<Vec<_>>>()?
                .iter()
                .any(|name| name == column);
            if !exists {
                self.conn.execute_batch(&format!(
                    "ALTER TABLE {table} ADD COLUMN {column} {sql_type};"
                ))?;
            }
            Ok(())
        }

        /// Store a new nota, returning its autoincrement id
        pub fn insert(&self, nota: &Nota) -> rusqlite::Result<i64> {
            let cols = nota.content().to_columns();
            let sc = nota.scheduling();
            self.conn.execute(
                "INSERT INTO notas
                   (kind, word, gaps, gap_start, gap_len, split_at,
                    source_lang, target_lang,
                    source_word, target_word, group_name,
                    interval, repetitions, easiness, due_date)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
                params![
                    cols.kind,
                    cols.word,
                    cols.gaps,
                    cols.gap_start,
                    cols.gap_len,
                    cols.split_at,
                    cols.source_lang,
                    cols.target_lang,
                    cols.source_word,
                    cols.target_word,
                    nota.group(),
                    sc.interval(),
                    sc.repetitions(),
                    sc.easiness(),
                    sc.due_date().to_julian_day(),
                ],
            )?;
            Ok(self.conn.last_insert_rowid())
        }

        /// Persist the updated SM-2 state of an existing nota
        pub fn update_scheduling(&self, id: i64, nota: &Nota) -> rusqlite::Result<()> {
            let sc = nota.scheduling();
            self.conn.execute(
                "UPDATE notas
                   SET interval = ?1, repetitions = ?2, easiness = ?3, due_date = ?4
                 WHERE id = ?5",
                params![
                    sc.interval(),
                    sc.repetitions(),
                    sc.easiness(),
                    sc.due_date().to_julian_day(),
                    id,
                ],
            )?;
            Ok(())
        }

        /// Delete the nota with `id`, returning how many rows were removed
        pub fn delete(&self, id: i64) -> rusqlite::Result<usize> {
            self.conn
                .execute("DELETE FROM notas WHERE id = ?1", params![id])
        }

        /// All notas ordered by id
        pub fn all(&self) -> rusqlite::Result<Vec<(i64, Nota)>> {
            self.select_by("SELECT * FROM notas ORDER BY id", params![])
        }

        /// Notas in a given deck/group
        pub fn by_group(&self, group: &str) -> rusqlite::Result<Vec<(i64, Nota)>> {
            self.select_by(
                "SELECT * FROM notas WHERE group_name = ?1 ORDER BY id",
                params![group],
            )
        }

        /// All distinct deck/group names, alphabetically
        pub fn groups(&self) -> rusqlite::Result<Vec<String>> {
            let mut stmt = self
                .conn
                .prepare("SELECT DISTINCT group_name FROM notas ORDER BY group_name")?;
            let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
            rows.collect()
        }

        /// Notas due on or before `on`
        pub fn due(&self, on: Date) -> rusqlite::Result<Vec<(i64, Nota)>> {
            self.select_by(
                "SELECT * FROM notas WHERE due_date <= ?1 ORDER BY due_date",
                params![on.to_julian_day()],
            )
        }

        /// Notas in `group` due on or before `on`
        pub fn due_by_group(&self, on: Date, group: &str) -> rusqlite::Result<Vec<(i64, Nota)>> {
            self.select_by(
                "SELECT * FROM notas
                  WHERE due_date <= ?1 AND group_name = ?2
                  ORDER BY due_date",
                params![on.to_julian_day(), group],
            )
        }

        /// One row per group with due and total card counts
        pub fn group_stats(&self, on: Date) -> rusqlite::Result<Vec<GroupStats>> {
            let mut stmt = self.conn.prepare(
                "SELECT group_name,
                        COUNT(*),
                        SUM(CASE WHEN due_date <= ?1 THEN 1 ELSE 0 END)
                   FROM notas
                  GROUP BY group_name
                  ORDER BY group_name",
            )?;
            let rows = stmt.query_map(params![on.to_julian_day()], |row| {
                let total: i64 = row.get(1)?;
                let due: i64 = row.get(2)?;
                Ok(GroupStats {
                    name: row.get(0)?,
                    due: due as usize,
                    total: total as usize,
                })
            })?;
            rows.collect()
        }

        fn select_by<P: rusqlite::Params>(
            &self,
            sql: &str,
            params: P,
        ) -> rusqlite::Result<Vec<(i64, Nota)>> {
            let mut stmt = self.conn.prepare(sql)?;
            let rows = stmt.query_map(params, nota_from_row)?;
            rows.collect::<rusqlite::Result<Vec<(i64, Nota)>>>()
        }
    }

    /// Convert one SQLite row into `(id, Nota)`.
    /// Column order is irrelevant: values are fetched by name.
    fn nota_from_row(row: &rusqlite::Row) -> rusqlite::Result<(i64, Nota)> {
        let cols = CardColumns {
            kind: row.get("kind")?,
            word: row.get("word")?,
            gaps: row.get("gaps")?,
            gap_start: row.get("gap_start")?,
            gap_len: row.get("gap_len")?,
            split_at: row.get("split_at")?,
            source_lang: row.get("source_lang")?,
            target_lang: row.get("target_lang")?,
            source_word: row.get("source_word")?,
            target_word: row.get("target_word")?,
        };
        let content = CardKind::from_columns(cols).map_err(data_err)?;

        let group: String = row.get("group_name")?;
        let interval: u32 = row.get("interval")?;
        let repetitions: u32 = row.get("repetitions")?;
        let easiness: f32 = row.get("easiness")?;
        let due_day: i32 = row.get("due_date")?;
        let due_date = Date::from_julian_day(due_day).map_err(|e| data_err(e.to_string()))?;

        Ok((
            row.get("id")?,
            Nota::from_parts(
                content,
                Scheduling::from_parts(interval, repetitions, due_date, easiness),
                group,
            ),
        ))
    }

    /// Wrap a data-shape error as a SQLite conversion error
    fn data_err(msg: String) -> rusqlite::Error {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, msg.into())
    }
}

/// Command line interface
pub mod cli_api {
    use std::path::PathBuf;

    use clap::{Parser, Subcommand};

    use crate::cards::{Card, CardKind, CardStatus, FillGap, LetterGap, Separator, Translation};
    use crate::lang::LangIso;
    use crate::nota::Nota;

    #[derive(Parser, Debug)]
    #[command(version, about, long_about = None)]
    pub struct Cli {
        /// Path to the SQLite database
        #[arg(long = "db", default_value_os_t = default_db_path(), value_name = "PATH")]
        pub db: PathBuf,

        #[command(subcommand)]
        pub command: Command,
    }

    #[derive(Subcommand, Debug)]
    pub enum Command {
        /// Launch the interactive TUI
        Tui,
        /// Create cards interactively (TUI)
        Create,
        /// Add a new nota (no subcommand opens the creation TUI)
        Add {
            /// Which kind of card to add
            #[command(subcommand)]
            card: Option<CardCmd>,
        },
        /// List notas, optionally filtered by group
        List {
            /// Restrict to this deck/group
            #[arg(short, long)]
            group: Option<String>,
        },
        /// List notas that are due to be reviewed
        Due,
        /// Delete a nota by its id
        Remove {
            /// The nota's id (from `list` / `due`)
            id: i64,
        },
    }

    #[derive(Subcommand, Debug)]
    pub enum CardCmd {
        /// Word with grapheme-position gaps, e.g. "grapheme" gaps 0,3,5
        FillGap {
            /// The word to learn
            word: String,
            /// Gap grapheme positions, comma separated (0,3,5)
            #[arg(short, long, value_delimiter = ',')]
            gaps: Vec<usize>,
            /// Deck/group name
            #[arg(short = 'G', long, default_value = "default")]
            group: String,
        },
        /// Word with one or two adjacent letters hidden as a blank
        LetterGap {
            /// The word to learn (e.g. "аллегория")
            word: String,
            /// Grapheme index where the blank starts (0-based)
            #[arg(short, long, default_value_t = 0)]
            start: usize,
            /// Blank length: 1 or 2 letters
            #[arg(short, long, default_value_t = 1)]
            len: usize,
            /// Deck/group name
            #[arg(short = 'G', long, default_value = "default")]
            group: String,
        },
        /// Word/phrase that may be joined, separated, or hyphenated
        Separator {
            /// Correct full form, e.g. "сколько-нибудь", "в виде", "вконец"
            answer: String,
            /// Grapheme index of the separator or join boundary (0-based)
            #[arg(short, long, default_value_t = 1)]
            split: usize,
            /// Deck/group name
            #[arg(short = 'G', long, default_value = "default")]
            group: String,
        },
        /// A foreign-word translation pair
        Translation {
            /// ISO code of the source language
            source_lang: LangIso,
            /// Word to translate from (shown as the prompt)
            source_word: String,
            /// ISO code of the target language
            target_lang: LangIso,
            /// Word to translate to (the answer you will type)
            target_word: String,
            /// Deck/group name
            #[arg(short = 'G', long, default_value = "default")]
            group: String,
        },
    }

    impl CardCmd {
        /// Build a `Nota` owning this command (card + its group)
        pub fn into_nota(self) -> Nota {
            let group = self.group();
            Nota::new(self.into(), group)
        }

        /// The deck/group this command targets
        pub fn group(&self) -> String {
            match self {
                CardCmd::FillGap { group, .. }
                | CardCmd::LetterGap { group, .. }
                | CardCmd::Separator { group, .. }
                | CardCmd::Translation { group, .. } => group.clone(),
            }
        }
    }

    impl From<CardCmd> for CardKind {
        fn from(cmd: CardCmd) -> Self {
            match cmd {
                CardCmd::FillGap { word, gaps, .. } => CardKind::FillGap(FillGap::new(word, gaps)),
                CardCmd::LetterGap {
                    word, start, len, ..
                } => CardKind::LetterGap(LetterGap::new(word, start, len)),
                CardCmd::Separator { answer, split, .. } => {
                    CardKind::Separator(Separator::new(answer, split))
                }
                CardCmd::Translation {
                    source_lang,
                    source_word,
                    target_lang,
                    target_word,
                    ..
                } => CardKind::Translation(Translation::new(
                    source_lang,
                    source_word,
                    target_lang,
                    target_word,
                )),
            }
        }
    }

    /// Default database path under the XDG data directory:
    /// `$XDG_DATA_HOME/kiokurs/kiokurs.db`, or `$HOME/.local/share/kiokurs/kiokurs.db`.
    pub fn default_db_path() -> PathBuf {
        let base = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share"))
            })
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("kiokurs").join("kiokurs.db")
    }

    /// Pretty-print a table of `(id, Nota)` rows (used by `list` and `due`)
    pub fn print_notas(rows: &[(i64, Nota)]) {
        if rows.is_empty() {
            println!("  (none)");
            return;
        }
        println!(
            "{:<4} {:<12} {:<10} {:>6} {:>6} {:>10} {:>6}  CARD",
            "ID", "KIND", "GROUP", "REPS", "INT", "DUE", "EF"
        );
        for (id, nota) in rows {
            let s = nota.scheduling();
            println!(
                "{:<4} {:<12} {:<10} {:>6} {:>6} {:>10} {:>6.2}  {}",
                id,
                nota.content().kind_str(),
                nota.group(),
                s.repetitions(),
                s.interval(),
                s.due_date(),
                s.easiness(),
                nota.content().display_content(CardStatus::Unsolved),
            );
        }
    }
}

/// Terminal user interface
pub mod tui_api {
    use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
    use ratatui::{
        DefaultTerminal, Frame,
        buffer::Buffer,
        layout::{Constraint, Layout, Rect},
        style::{Color, Modifier, Style, Stylize},
        symbols::border,
        text::{Line, Span, Text},
        widgets::{Block, Paragraph, Widget},
    };
    use std::io;
    use unicode_segmentation::UnicodeSegmentation;

    use crate::cards::{
        Card, CardKind, CardStatus, Correctness, FillGap, LetterGap, Separator, Translation,
    };
    use crate::database::{Database, GroupStats};
    use crate::lang::LangIso;
    use crate::nota::Nota;
    use crate::sm2::{QUALITIES, today};

    /// Which interaction step the TUI is on
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Screen {
        /// Pick a group (or all groups) to review
        Menu,
        /// Type the answer to a card
        Answer,
        /// Grade your answer quality (0..=5)
        Quality,
    }

    /// Longest-common-subsequence alignment of two grapheme slices.
    /// Returns, per slice, which graphemes are part of the common
    /// subsequence (`true` = matched, `false` = a mistake).
    fn diff_matches(a: &[&str], b: &[&str]) -> (Vec<bool>, Vec<bool>) {
        let (n, m) = (a.len(), b.len());
        // dp[i][j] = LCS length of a[i..] and b[j..]
        let mut dp = vec![vec![0usize; m + 1]; n + 1];
        for i in (0..n).rev() {
            for j in (0..m).rev() {
                dp[i][j] = if a[i] == b[j] {
                    dp[i + 1][j + 1] + 1
                } else {
                    dp[i + 1][j].max(dp[i][j + 1])
                };
            }
        }
        let (mut i, mut j) = (0, 0);
        let (mut a_match, mut b_match) = (vec![false; n], vec![false; m]);
        while i < n && j < m {
            if a[i] == b[j] {
                a_match[i] = true;
                b_match[j] = true;
                i += 1;
                j += 1;
            } else if dp[i + 1][j] >= dp[i][j + 1] {
                i += 1;
            } else {
                j += 1;
            }
        }
        (a_match, b_match)
    }

    /// Styled spans for `graphemes`: matched ones plain, mistakes red and bold
    fn diff_spans(graphemes: &[&str], matched: &[bool]) -> Vec<Span<'static>> {
        graphemes
            .iter()
            .zip(matched)
            .map(|(g, ok)| {
                let style = if *ok {
                    Style::default()
                } else {
                    Style::default().fg(Color::Red).bold()
                };
                Span::styled((*g).to_string(), style)
            })
            .collect()
    }

    /// A single-line text field that edits by grapheme cluster.
    #[derive(Clone, Default)]
    struct TextInput {
        value: String,
        cursor: usize,
    }

    impl TextInput {
        fn new(value: &str) -> Self {
            let value = value.to_owned();
            let cursor = value.graphemes(true).count();
            Self { value, cursor }
        }

        fn grapheme_len(&self) -> usize {
            self.value.graphemes(true).count()
        }

        /// Byte offset of the grapheme at the current cursor position
        fn byte_index(&self) -> usize {
            self.value
                .grapheme_indices(true)
                .map(|(i, _)| i)
                .nth(self.cursor)
                .unwrap_or(self.value.len())
        }

        fn insert(&mut self, ch: char) {
            let before = self.grapheme_len();
            let at = self.byte_index();
            self.value.insert(at, ch);
            let after = self.grapheme_len();
            self.cursor = (self.cursor + after.saturating_sub(before)).min(after);
        }

        fn backspace(&mut self) {
            if self.cursor == 0 {
                return;
            }
            let end = self.byte_index();
            let start = self
                .value
                .grapheme_indices(true)
                .map(|(i, _)| i)
                .nth(self.cursor - 1)
                .unwrap_or(0);
            self.value.replace_range(start..end, "");
            self.cursor -= 1;
        }

        fn delete(&mut self) {
            let graphemes: Vec<&str> = self.value.graphemes(true).collect();
            if self.cursor >= graphemes.len() {
                return;
            }
            let start = self.byte_index();
            let end = start + graphemes[self.cursor].len();
            self.value.replace_range(start..end, "");
        }

        fn left(&mut self) {
            self.cursor = self.cursor.saturating_sub(1);
        }

        fn right(&mut self) {
            self.cursor = (self.cursor + 1).min(self.grapheme_len());
        }

        /// Replace the value and move the cursor to its end
        fn set(&mut self, value: String) {
            self.value = value;
            self.cursor = self.grapheme_len();
        }

        /// The value with a reverse-video cursor at the current position
        fn line(&self) -> Line<'static> {
            let mut spans: Vec<Span<'static>> = Vec::new();
            for (i, g) in self.value.graphemes(true).enumerate() {
                let style = if i == self.cursor {
                    Style::default().reversed()
                } else {
                    Style::default()
                };
                spans.push(Span::styled(g.to_owned(), style));
            }
            if self.cursor >= self.grapheme_len() {
                spans.push(Span::styled(" ", Style::default().reversed()));
            }
            Line::from(spans)
        }
    }

    /// One field of an interactive card form
    fn input_line(
        label: &str,
        input: &TextInput,
        selected: bool,
        placeholder: &str,
    ) -> Line<'static> {
        let label_style = if selected {
            Style::default().fg(Color::Cyan).bold()
        } else {
            Style::default().fg(Color::DarkGray)
        };
        let mut spans = vec![Span::styled(
            format!("{} {label:<18}", if selected { ">" } else { " " }),
            label_style,
        )];
        if selected {
            spans.extend(input.line().spans);
        } else if input.value.is_empty() {
            spans.push(Span::styled(
                placeholder.to_owned(),
                Style::default().fg(Color::DarkGray),
            ));
        } else {
            spans.push(Span::raw(input.value.clone()));
        }
        Line::from(spans)
    }

    /// One numeric/adjustable field of an interactive card form
    fn value_line(label: &str, value: String, selected: bool, hint: &str) -> Line<'static> {
        let label_style = if selected {
            Style::default().fg(Color::Cyan).bold()
        } else {
            Style::default().fg(Color::DarkGray)
        };
        let mut spans = vec![Span::styled(
            format!("{} {label:<18}", if selected { ">" } else { " " }),
            label_style,
        )];
        let value_style = if selected {
            Style::default().bold()
        } else {
            Style::default()
        };
        spans.push(Span::styled(value, value_style));
        if selected && !hint.is_empty() {
            spans.push(Span::styled(
                format!("  {hint}"),
                Style::default().fg(Color::DarkGray),
            ));
        }
        Line::from(spans)
    }

    /// Advance a field index by `delta`, clamped to `0..count`
    fn step_field(field: &mut usize, delta: isize, count: usize) {
        let next = *field as isize + delta;
        *field = next.clamp(0, count.saturating_sub(1) as isize) as usize;
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum CreateKind {
        LetterGap,
        Separator,
        FillGap,
        Translation,
    }

    impl CreateKind {
        const ALL: [Self; 4] = [
            Self::LetterGap,
            Self::Separator,
            Self::FillGap,
            Self::Translation,
        ];

        fn title(self) -> &'static str {
            match self {
                Self::LetterGap => "One/two-letter blank",
                Self::Separator => "Joined / separate / hyphen",
                Self::FillGap => "Fill-gap word",
                Self::Translation => "Translation pair",
            }
        }

        fn description(self) -> &'static str {
            match self {
                Self::LetterGap => "hide 1-2 adjacent letters, e.g. а(л/лл)егория",
                Self::Separator => "hide a separator, e.g. сколько?нибудь",
                Self::FillGap => "hide several chosen letters, e.g. ..aph..me",
                Self::Translation => "type the foreign word, e.g. hello -> hola",
            }
        }

        fn instruction(self) -> &'static str {
            match self {
                Self::LetterGap => {
                    " <Tab> field  <Up/Down> group  <Left/Right> adjust  <Enter> next/save  <Ctrl+S> save "
                }
                Self::Separator => {
                    " <Tab> field  <Up/Down> group  <Left/Right> move split  <Enter> next/save  <Ctrl+S> save "
                }
                Self::FillGap => {
                    " <Tab> field  <Up/Down> group  <Left/Right> move  <Space> hide  <Enter> next/save  <Ctrl+S> save "
                }
                Self::Translation => {
                    " <Tab> field  <Up/Down> group  <Enter> next/save  <Ctrl+S> save  <Esc> back "
                }
            }
        }
    }

    struct LetterGapDraft {
        word: TextInput,
        start: usize,
        len: usize,
        group: TextInput,
        field: usize,
        error: Option<String>,
    }

    impl Default for LetterGapDraft {
        fn default() -> Self {
            Self {
                word: TextInput::default(),
                start: 0,
                len: 1,
                group: TextInput::new("default"),
                field: 0,
                error: None,
            }
        }
    }

    impl LetterGapDraft {
        fn sync(&mut self) {
            let graphemes = self.word.grapheme_len();
            self.start = self.start.min(graphemes.saturating_sub(self.len));
        }

        fn build(&self) -> Result<(CardKind, String), String> {
            if self.word.value.trim().is_empty() {
                return Err("the word must not be empty".into());
            }
            let card = LetterGap::new(self.word.value.clone(), self.start, self.len);
            let kind = CardKind::LetterGap(card);
            kind.validate()?;
            Ok((kind, group_or_default(&self.group)))
        }
    }

    struct SeparatorDraft {
        answer: TextInput,
        /// Grapheme index of the separator or join boundary
        split: usize,
        group: TextInput,
        field: usize,
        error: Option<String>,
    }

    impl Default for SeparatorDraft {
        fn default() -> Self {
            Self {
                answer: TextInput::default(),
                split: 1,
                group: TextInput::new("default"),
                field: 0,
                error: None,
            }
        }
    }

    impl SeparatorDraft {
        fn sync(&mut self) {
            let len = self.answer.grapheme_len();
            self.split = if len >= 2 {
                self.split.clamp(1, len - 1)
            } else {
                1
            };
        }

        fn build(&self) -> Result<(CardKind, String), String> {
            if self.answer.value.trim().is_empty() {
                return Err("the answer must not be empty".into());
            }
            let kind = CardKind::Separator(Separator::new(self.answer.value.clone(), self.split));
            kind.validate()?;
            Ok((kind, group_or_default(&self.group)))
        }
    }

    struct FillGapDraft {
        word: TextInput,
        hidden: Vec<bool>,
        cursor: usize,
        group: TextInput,
        field: usize,
        error: Option<String>,
    }

    impl Default for FillGapDraft {
        fn default() -> Self {
            Self {
                word: TextInput::default(),
                hidden: Vec::new(),
                cursor: 0,
                group: TextInput::new("default"),
                field: 0,
                error: None,
            }
        }
    }

    impl FillGapDraft {
        fn sync(&mut self) {
            let graphemes = self.word.grapheme_len();
            self.hidden.resize(graphemes, false);
            self.cursor = if graphemes == 0 {
                0
            } else {
                self.cursor.min(graphemes - 1)
            };
        }

        fn toggle_current(&mut self) {
            if let Some(hidden) = self.hidden.get_mut(self.cursor) {
                *hidden = !*hidden;
            }
        }

        fn build(&self) -> Result<(CardKind, String), String> {
            if self.word.value.trim().is_empty() {
                return Err("the word must not be empty".into());
            }
            let gaps: Vec<usize> = self
                .hidden
                .iter()
                .enumerate()
                .filter_map(|(i, hidden)| hidden.then_some(i))
                .collect();
            let kind = CardKind::FillGap(FillGap::new(self.word.value.clone(), gaps));
            kind.validate()?;
            Ok((kind, group_or_default(&self.group)))
        }
    }

    const TRANSLATION_LABELS: [&str; 5] = [
        "Source language",
        "Source word",
        "Target language",
        "Target word",
        "Group",
    ];

    const TRANSLATION_PLACEHOLDERS: [&str; 5] = ["en", "hello", "es", "hola", "default"];

    struct TranslationDraft {
        fields: [TextInput; 5],
        field: usize,
        error: Option<String>,
    }

    impl Default for TranslationDraft {
        fn default() -> Self {
            let mut fields: [TextInput; 5] = std::array::from_fn(|_| TextInput::default());
            fields[4] = TextInput::new("default");
            Self {
                fields,
                field: 0,
                error: None,
            }
        }
    }

    impl TranslationDraft {
        fn build(&self) -> Result<(CardKind, String), String> {
            let language = |i: usize, name: &str| -> Result<LangIso, String> {
                let raw = self.fields[i].value.trim();
                if raw.is_empty() {
                    return Err(format!("{name} must not be empty (e.g. en)"));
                }
                raw.parse::<LangIso>()
                    .map_err(|_| format!("unknown {name} `{raw}`"))
            };
            let source_lang = language(0, "source language")?;
            let target_lang = language(2, "target language")?;
            let source_word = self.fields[1].value.trim();
            let target_word = self.fields[3].value.trim();
            if source_word.is_empty() {
                return Err("the source word must not be empty".into());
            }
            if target_word.is_empty() {
                return Err("the target word must not be empty".into());
            }
            Ok((
                CardKind::Translation(Translation::new(
                    source_lang,
                    source_word.to_owned(),
                    target_lang,
                    target_word.to_owned(),
                )),
                group_or_default(&self.fields[4]),
            ))
        }
    }

    fn group_or_default(group: &TextInput) -> String {
        let group = group.value.trim();
        if group.is_empty() {
            "default".to_owned()
        } else {
            group.to_owned()
        }
    }

    enum Draft {
        LetterGap(LetterGapDraft),
        Separator(SeparatorDraft),
        FillGap(FillGapDraft),
        Translation(TranslationDraft),
    }

    impl Draft {
        fn new(kind: CreateKind) -> Self {
            match kind {
                CreateKind::LetterGap => Draft::LetterGap(LetterGapDraft::default()),
                CreateKind::Separator => Draft::Separator(SeparatorDraft::default()),
                CreateKind::FillGap => Draft::FillGap(FillGapDraft::default()),
                CreateKind::Translation => Draft::Translation(TranslationDraft::default()),
            }
        }

        fn kind(&self) -> CreateKind {
            match self {
                Draft::LetterGap(_) => CreateKind::LetterGap,
                Draft::Separator(_) => CreateKind::Separator,
                Draft::FillGap(_) => CreateKind::FillGap,
                Draft::Translation(_) => CreateKind::Translation,
            }
        }

        fn build(&self) -> Result<(CardKind, String), String> {
            match self {
                Draft::LetterGap(draft) => draft.build(),
                Draft::Separator(draft) => draft.build(),
                Draft::FillGap(draft) => draft.build(),
                Draft::Translation(draft) => draft.build(),
            }
        }

        fn set_error(&mut self, error: Option<String>) {
            match self {
                Draft::LetterGap(draft) => draft.error = error,
                Draft::Separator(draft) => draft.error = error,
                Draft::FillGap(draft) => draft.error = error,
                Draft::Translation(draft) => draft.error = error,
            }
        }

        fn error(&self) -> Option<&str> {
            match self {
                Draft::LetterGap(draft) => draft.error.as_deref(),
                Draft::Separator(draft) => draft.error.as_deref(),
                Draft::FillGap(draft) => draft.error.as_deref(),
                Draft::Translation(draft) => draft.error.as_deref(),
            }
        }

        fn field_count(&self) -> usize {
            match self {
                Draft::LetterGap(_) => 4,
                Draft::Separator(_) => 3,
                Draft::FillGap(_) => 3,
                Draft::Translation(_) => 5,
            }
        }

        fn next_field(&mut self, delta: isize) {
            let count = self.field_count();
            match self {
                Draft::LetterGap(draft) => step_field(&mut draft.field, delta, count),
                Draft::Separator(draft) => step_field(&mut draft.field, delta, count),
                Draft::FillGap(draft) => step_field(&mut draft.field, delta, count),
                Draft::Translation(draft) => step_field(&mut draft.field, delta, count),
            }
        }

        /// True when the selected field is the deck/group field
        fn on_group_field(&self) -> bool {
            match self {
                Draft::LetterGap(draft) => draft.field == 3,
                Draft::Separator(draft) => draft.field == 2,
                Draft::FillGap(draft) => draft.field == 2,
                Draft::Translation(draft) => draft.field == 4,
            }
        }

        /// Replace the group field with the previous/next known group
        fn cycle_group(&mut self, groups: &[String], delta: isize) {
            match self {
                Draft::LetterGap(draft) => cycle_group_input(&mut draft.group, groups, delta),
                Draft::Separator(draft) => cycle_group_input(&mut draft.group, groups, delta),
                Draft::FillGap(draft) => cycle_group_input(&mut draft.group, groups, delta),
                Draft::Translation(draft) => cycle_group_input(&mut draft.fields[4], groups, delta),
            }
        }
    }

    /// Pick the previous/next value from `groups`, starting from the current one
    fn cycle_group_input(input: &mut TextInput, groups: &[String], delta: isize) {
        if groups.is_empty() {
            return;
        }
        let current = groups.iter().position(|group| group == input.value.trim());
        let index = match current {
            Some(index) => (index as isize + delta).rem_euclid(groups.len() as isize) as usize,
            None if delta < 0 => groups.len() - 1,
            None => 0,
        };
        input.set(groups[index].clone());
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum CreateScreen {
        Kind,
        Form,
        Saved,
    }

    /// Interactive card-creation wizard for every card kind.
    pub struct CreateApp {
        db: Database,
        /// Existing decks, offered as suggestions for the group field
        groups: Vec<String>,
        screen: CreateScreen,
        selected_kind: usize,
        draft: Option<Draft>,
        last_added: Option<(i64, String)>,
        exit: bool,
    }

    impl CreateApp {
        pub fn new(db: Database) -> Self {
            let groups = db.groups().unwrap_or_default();
            Self {
                db,
                groups,
                screen: CreateScreen::Kind,
                selected_kind: 0,
                draft: None,
                last_added: None,
                exit: false,
            }
        }

        fn open_draft(&mut self) {
            let kind = CreateKind::ALL[self.selected_kind];
            self.draft = Some(Draft::new(kind));
            self.screen = CreateScreen::Form;
        }

        fn save(&mut self) {
            let built = match self.draft.as_ref() {
                Some(draft) => draft.build(),
                None => return,
            };
            match built {
                Ok((kind, group)) => {
                    let nota = Nota::new(kind, group.clone());
                    match self.db.insert(&nota) {
                        Ok(id) => {
                            if !self.groups.iter().any(|known| known == &group) {
                                self.groups.push(group.clone());
                                self.groups.sort();
                            }
                            self.last_added = Some((id, group));
                            self.screen = CreateScreen::Saved;
                        }
                        Err(e) => {
                            if let Some(draft) = &mut self.draft {
                                draft.set_error(Some(format!("database error: {e}")));
                            }
                        }
                    }
                }
                Err(message) => {
                    if let Some(draft) = &mut self.draft {
                        draft.set_error(Some(message));
                    }
                }
            }
        }

        fn handle_key_event(&mut self, key: KeyEvent) {
            match self.screen {
                CreateScreen::Kind => match key.code {
                    KeyCode::Up => {
                        self.selected_kind = self.selected_kind.saturating_sub(1);
                    }
                    KeyCode::Down => {
                        self.selected_kind =
                            (self.selected_kind + 1).min(CreateKind::ALL.len() - 1);
                    }
                    KeyCode::Enter => self.open_draft(),
                    KeyCode::Esc => self.exit = true,
                    _ => {}
                },
                CreateScreen::Form => self.handle_form_key(key),
                CreateScreen::Saved => match key.code {
                    KeyCode::Enter => {
                        self.draft = None;
                        self.screen = CreateScreen::Kind;
                    }
                    KeyCode::Esc => self.exit = true,
                    _ => {}
                },
            }
        }

        fn handle_form_key(&mut self, key: KeyEvent) {
            if key.modifiers.contains(KeyModifiers::CONTROL)
                && matches!(key.code, KeyCode::Char('s' | 'S'))
            {
                self.save();
                return;
            }

            let mut save_requested = false;
            match key.code {
                KeyCode::Esc => {
                    self.screen = CreateScreen::Kind;
                    self.draft = None;
                }
                KeyCode::Tab => {
                    if let Some(draft) = &mut self.draft {
                        draft.next_field(1);
                    }
                }
                KeyCode::BackTab => {
                    if let Some(draft) = &mut self.draft {
                        draft.next_field(-1);
                    }
                }
                KeyCode::Up => {
                    let groups = self.groups.clone();
                    if let Some(draft) = &mut self.draft {
                        if draft.on_group_field() {
                            draft.cycle_group(&groups, -1);
                        } else {
                            draft.next_field(-1);
                        }
                    }
                }
                KeyCode::Down => {
                    let groups = self.groups.clone();
                    if let Some(draft) = &mut self.draft {
                        if draft.on_group_field() {
                            draft.cycle_group(&groups, 1);
                        } else {
                            draft.next_field(1);
                        }
                    }
                }
                _ => {
                    if let Some(draft) = &mut self.draft {
                        draft.set_error(None);
                    }
                    let Some(draft) = &mut self.draft else { return };
                    match draft {
                        Draft::LetterGap(draft) => match key.code {
                            KeyCode::Char(c) => match draft.field {
                                0 => {
                                    draft.word.insert(c);
                                    draft.sync();
                                }
                                3 => draft.group.insert(c),
                                _ => {}
                            },
                            KeyCode::Backspace => match draft.field {
                                0 => {
                                    draft.word.backspace();
                                    draft.sync();
                                }
                                3 => draft.group.backspace(),
                                _ => {}
                            },
                            KeyCode::Delete => match draft.field {
                                0 => {
                                    draft.word.delete();
                                    draft.sync();
                                }
                                3 => draft.group.delete(),
                                _ => {}
                            },
                            KeyCode::Left => match draft.field {
                                0 => draft.word.left(),
                                3 => draft.group.left(),
                                1 => {
                                    draft.start = draft.start.saturating_sub(1);
                                    draft.error = None;
                                }
                                2 => {
                                    draft.len = 1;
                                    draft.sync();
                                    draft.error = None;
                                }
                                _ => {}
                            },
                            KeyCode::Right => match draft.field {
                                0 => draft.word.right(),
                                3 => draft.group.right(),
                                1 => {
                                    let max = draft.word.grapheme_len().saturating_sub(draft.len);
                                    draft.start = (draft.start + 1).min(max);
                                    draft.error = None;
                                }
                                2 => {
                                    draft.len = 2;
                                    draft.sync();
                                    draft.error = None;
                                }
                                _ => {}
                            },
                            KeyCode::Enter => {
                                if draft.field < 3 {
                                    draft.field += 1;
                                } else {
                                    save_requested = true;
                                }
                            }
                            _ => {}
                        },
                        Draft::Separator(draft) => match key.code {
                            KeyCode::Char(c) => match draft.field {
                                0 => {
                                    draft.answer.insert(c);
                                    draft.sync();
                                }
                                2 => draft.group.insert(c),
                                _ => {}
                            },
                            KeyCode::Backspace => match draft.field {
                                0 => {
                                    draft.answer.backspace();
                                    draft.sync();
                                }
                                2 => draft.group.backspace(),
                                _ => {}
                            },
                            KeyCode::Delete => match draft.field {
                                0 => {
                                    draft.answer.delete();
                                    draft.sync();
                                }
                                2 => draft.group.delete(),
                                _ => {}
                            },
                            KeyCode::Left => match draft.field {
                                0 => draft.answer.left(),
                                2 => draft.group.left(),
                                1 => {
                                    draft.split = draft.split.saturating_sub(1).max(1);
                                    draft.error = None;
                                }
                                _ => {}
                            },
                            KeyCode::Right => match draft.field {
                                0 => draft.answer.right(),
                                2 => draft.group.right(),
                                1 => {
                                    let max = draft.answer.grapheme_len().saturating_sub(1);
                                    draft.split = (draft.split + 1).min(max.max(1));
                                    draft.error = None;
                                }
                                _ => {}
                            },
                            KeyCode::Enter => {
                                if draft.field < 2 {
                                    draft.field += 1;
                                } else {
                                    save_requested = true;
                                }
                            }
                            _ => {}
                        },
                        Draft::FillGap(draft) => match key.code {
                            KeyCode::Char(c) => match draft.field {
                                0 => {
                                    draft.word.insert(c);
                                    draft.sync();
                                    draft.error = None;
                                }
                                1 => {
                                    if c == ' ' {
                                        draft.toggle_current();
                                        draft.error = None;
                                    }
                                }
                                2 => draft.group.insert(c),
                                _ => {}
                            },
                            KeyCode::Backspace => match draft.field {
                                0 => {
                                    draft.word.backspace();
                                    draft.sync();
                                }
                                2 => draft.group.backspace(),
                                _ => {}
                            },
                            KeyCode::Delete => match draft.field {
                                0 => {
                                    draft.word.delete();
                                    draft.sync();
                                }
                                2 => draft.group.delete(),
                                _ => {}
                            },
                            KeyCode::Left => match draft.field {
                                0 => draft.word.left(),
                                1 => draft.cursor = draft.cursor.saturating_sub(1),
                                2 => draft.group.left(),
                                _ => {}
                            },
                            KeyCode::Right => match draft.field {
                                0 => draft.word.right(),
                                1 => {
                                    let max = draft.word.grapheme_len().saturating_sub(1);
                                    draft.cursor = (draft.cursor + 1).min(max);
                                }
                                2 => draft.group.right(),
                                _ => {}
                            },
                            KeyCode::Enter => {
                                if draft.field < 2 {
                                    draft.field += 1;
                                } else {
                                    save_requested = true;
                                }
                            }
                            _ => {}
                        },
                        Draft::Translation(draft) => match key.code {
                            KeyCode::Char(c) => draft.fields[draft.field].insert(c),
                            KeyCode::Backspace => draft.fields[draft.field].backspace(),
                            KeyCode::Delete => draft.fields[draft.field].delete(),
                            KeyCode::Left => draft.fields[draft.field].left(),
                            KeyCode::Right => draft.fields[draft.field].right(),
                            KeyCode::Enter => {
                                if draft.field < 4 {
                                    draft.field += 1;
                                } else {
                                    save_requested = true;
                                }
                            }
                            _ => {}
                        },
                    }
                }
            }
            if save_requested {
                self.save();
            }
        }

        pub fn run(&mut self, terminal: &mut DefaultTerminal) -> io::Result<()> {
            while !self.exit {
                terminal.draw(|frame| {
                    frame.render_widget(&*self, frame.area());
                })?;
                match event::read()? {
                    Event::Key(key) if key.kind == KeyEventKind::Press => {
                        self.handle_key_event(key)
                    }
                    _ => {}
                }
            }
            Ok(())
        }

        fn render_kind(&self, area: Rect, buf: &mut Buffer) {
            let block = Block::bordered()
                .title(Line::from(" Kiokurs · New card ".bold()).centered())
                .title_bottom(
                    Line::from(vec![
                        " <Up/Down>".green().bold(),
                        " choose  ".into(),
                        "<Enter>".green().bold(),
                        " open  ".into(),
                        "<Esc>".blue().bold(),
                        " exit ".into(),
                    ])
                    .centered(),
                )
                .border_set(border::PLAIN);
            let inner = block.inner(area);
            block.render(area, buf);

            let mut lines = vec![
                Line::from("What kind of card would you like to add?".bold()),
                Line::default(),
            ];
            for (i, kind) in CreateKind::ALL.iter().enumerate() {
                let selected = i == self.selected_kind;
                let marker = if selected { ">" } else { " " };
                let title = if selected {
                    Line::from(format!("{marker} {}", kind.title()))
                        .bold()
                        .cyan()
                } else {
                    Line::from(format!("{marker} {}", kind.title()))
                };
                lines.push(title);
                lines.push(Line::from(format!("    {}", kind.description())).fg(Color::DarkGray));
                lines.push(Line::default());
            }
            Paragraph::new(Text::from(lines)).render(inner, buf);
        }

        fn render_saved(&self, area: Rect, buf: &mut Buffer) {
            let block = Block::bordered()
                .title(Line::from(" Kiokurs · Card added ".bold()).centered())
                .title_bottom(
                    Line::from(vec![
                        " <Enter>".green().bold(),
                        " add another  ".into(),
                        "<Esc>".blue().bold(),
                        " exit ".into(),
                    ])
                    .centered(),
                )
                .border_set(border::PLAIN);
            let inner = block.inner(area);
            block.render(area, buf);

            let (id, group) = self
                .last_added
                .as_ref()
                .cloned()
                .unwrap_or((0, String::new()));
            let lines = vec![
                Line::from(format!("Added nota #{id}"))
                    .bold()
                    .green()
                    .centered(),
                Line::from(format!("group `{group}`")).centered(),
                Line::default(),
                Line::from("Press <Enter> to create another card, or <Esc> to exit.").centered(),
            ];
            Paragraph::new(Text::from(lines)).render(inner, buf);
        }

        fn render_form(&self, area: Rect, buf: &mut Buffer) {
            let Some(draft) = &self.draft else { return };
            let block = Block::bordered()
                .title(
                    Line::from(format!(" Kiokurs · {} ", draft.kind().title()).bold()).centered(),
                )
                .title_bottom(Line::from(draft.kind().instruction()).centered())
                .border_set(border::PLAIN);
            let inner = block.inner(area);
            block.render(area, buf);

            let [fields_area, preview_area, message_area] = Layout::vertical([
                Constraint::Min(3),
                Constraint::Length(4),
                Constraint::Length(1),
            ])
            .areas(inner);

            match draft {
                Draft::LetterGap(letter) => {
                    let mut lines = vec![
                        input_line("Word", &letter.word, letter.field == 0, "e.g. аллегория"),
                        value_line(
                            "Blank starts at",
                            letter.start.to_string(),
                            letter.field == 1,
                            "<Left/Right>",
                        ),
                        value_line(
                            "Blank length",
                            letter.len.to_string(),
                            letter.field == 2,
                            "<Left=1 Right=2>",
                        ),
                        input_line("Group", &letter.group, letter.field == 3, "default"),
                    ];
                    if letter.word.grapheme_len() == 0 {
                        lines.push(
                            Line::from("Type the word first; then set where the blank starts.")
                                .fg(Color::DarkGray),
                        );
                    }
                    if let Some(groups) = self.known_groups_line() {
                        lines.push(groups);
                    }
                    Paragraph::new(Text::from(lines)).render(fields_area, buf);
                    self.render_letter_gap_preview(preview_area, letter, buf);
                }
                Draft::Separator(separator) => {
                    let mut lines = vec![
                        input_line(
                            "Answer",
                            &separator.answer,
                            separator.field == 0,
                            "e.g. сколько-нибудь",
                        ),
                        value_line(
                            "Split at",
                            separator.split.to_string(),
                            separator.field == 1,
                            "<Left/Right>",
                        ),
                        input_line("Group", &separator.group, separator.field == 2, "default"),
                    ];
                    if separator.answer.grapheme_len() < 2 {
                        lines.push(
                            Line::from("Type the full word or phrase first.").fg(Color::DarkGray),
                        );
                    }
                    if let Some(groups) = self.known_groups_line() {
                        lines.push(groups);
                    }
                    Paragraph::new(Text::from(lines)).render(fields_area, buf);
                    self.render_separator_preview(preview_area, separator, buf);
                }
                Draft::FillGap(fill) => {
                    let mut lines = vec![
                        input_line("Word", &fill.word, fill.field == 0, "e.g. grapheme"),
                        self.fill_gap_selection_line(fill, fill.field == 1),
                        input_line("Group", &fill.group, fill.field == 2, "default"),
                    ];
                    if fill.word.grapheme_len() == 0 {
                        lines.push(
                            Line::from("Type the word first; then hide letters.")
                                .fg(Color::DarkGray),
                        );
                    }
                    if let Some(groups) = self.known_groups_line() {
                        lines.push(groups);
                    }
                    Paragraph::new(Text::from(lines)).render(fields_area, buf);
                    self.render_fill_gap_preview(preview_area, fill, buf);
                }
                Draft::Translation(translation) => {
                    let mut lines: Vec<Line> = (0..5)
                        .map(|i| {
                            input_line(
                                TRANSLATION_LABELS[i],
                                &translation.fields[i],
                                translation.field == i,
                                TRANSLATION_PLACEHOLDERS[i],
                            )
                        })
                        .collect();
                    if let Some(groups) = self.known_groups_line() {
                        lines.push(groups);
                    }
                    Paragraph::new(Text::from(lines)).render(fields_area, buf);
                    self.render_translation_preview(preview_area, translation, buf);
                }
            }

            if let Some(error) = draft.error() {
                Paragraph::new(Line::from(format!("! {error}")).red().bold())
                    .render(message_area, buf);
            }
        }

        /// A hint line listing decks already present in the database
        fn known_groups_line(&self) -> Option<Line<'static>> {
            if self.groups.is_empty() {
                None
            } else {
                Some(
                    Line::from(format!(
                        "  Known groups (<Up/Down> on Group): {}",
                        self.groups.join(", ")
                    ))
                    .fg(Color::DarkGray),
                )
            }
        }

        fn render_separator_preview(&self, area: Rect, draft: &SeparatorDraft, buf: &mut Buffer) {
            let len = draft.answer.grapheme_len();
            let card = (len >= 2 && draft.split > 0 && draft.split < len)
                .then(|| Separator::new(draft.answer.value.clone(), draft.split));
            let (prompt, answer) = if draft.answer.value.trim().is_empty() {
                ("(empty)".to_owned(), String::new())
            } else if let Some(card) = &card {
                (card.display_content(CardStatus::Unsolved), card.answer())
            } else {
                (
                    format!("(set split between 1 and {})", len.saturating_sub(1)),
                    draft.answer.value.clone(),
                )
            };
            let lines = vec![
                Line::from(vec![
                    Span::styled("Prompt   ", Style::default().fg(Color::DarkGray)),
                    Span::styled(prompt, Style::default().fg(Color::Red).bold()),
                ]),
                Line::from(vec![
                    Span::styled("Answer   ", Style::default().fg(Color::DarkGray)),
                    Span::styled(answer, Style::default().fg(Color::Green).bold()),
                ]),
            ];
            let block = Block::bordered()
                .title(Line::from(" Preview "))
                .border_set(border::PLAIN);
            Paragraph::new(Text::from(lines))
                .block(block)
                .render(area, buf);
        }

        fn render_letter_gap_preview(&self, area: Rect, draft: &LetterGapDraft, buf: &mut Buffer) {
            let graphemes: Vec<&str> = draft.word.value.graphemes(true).collect();
            let card = (draft.start + draft.len <= graphemes.len())
                .then(|| LetterGap::new(draft.word.value.clone(), draft.start, draft.len));
            let answer = card.as_ref().map(LetterGap::answer).unwrap_or_default();
            let notation = card
                .as_ref()
                .map(LetterGap::blank_notation)
                .unwrap_or_default();

            let mut preview: Vec<Span<'static>> = Vec::new();
            let mut i = 0;
            while i < graphemes.len() {
                if i == draft.start && card.is_some() {
                    preview.push(Span::styled(
                        format!("({notation})"),
                        Style::default().fg(Color::Red).bold(),
                    ));
                    i += draft.len;
                } else {
                    preview.push(Span::raw(graphemes[i].to_owned()));
                    i += 1;
                }
            }
            if graphemes.is_empty() {
                preview.push(Span::styled(
                    "(empty)",
                    Style::default().fg(Color::DarkGray),
                ));
            }
            let choices = if notation.is_empty() {
                String::new()
            } else {
                format!("  (choices {notation})")
            };
            let lines = vec![
                Line::from(
                    vec![Span::styled(
                        "Preview  ",
                        Style::default().fg(Color::DarkGray),
                    )]
                    .into_iter()
                    .chain(preview)
                    .collect::<Vec<_>>(),
                ),
                Line::from(vec![
                    Span::styled("Answer   ", Style::default().fg(Color::DarkGray)),
                    Span::styled(answer, Style::default().fg(Color::Red).bold()),
                    Span::styled(choices, Style::default().fg(Color::DarkGray)),
                ]),
            ];
            let block = Block::bordered()
                .title(Line::from(" Preview "))
                .border_set(border::PLAIN);
            Paragraph::new(Text::from(lines))
                .block(block)
                .render(area, buf);
        }

        fn fill_gap_selection_line(&self, draft: &FillGapDraft, selected: bool) -> Line<'static> {
            let mut spans = vec![Span::styled(
                format!(
                    "{} {:<18}",
                    if selected { ">" } else { " " },
                    "Hidden letters"
                ),
                if selected {
                    Style::default().fg(Color::Cyan).bold()
                } else {
                    Style::default().fg(Color::DarkGray)
                },
            )];
            if draft.word.grapheme_len() == 0 {
                spans.push(Span::styled(
                    "(type the word first)",
                    Style::default().fg(Color::DarkGray),
                ));
                return Line::from(spans);
            }
            for (i, g) in draft.word.value.graphemes(true).enumerate() {
                let hidden = draft.hidden.get(i).copied().unwrap_or(false);
                let mut style = if hidden {
                    Style::default().fg(Color::Red).bold()
                } else {
                    Style::default()
                };
                if selected && i == draft.cursor {
                    style = style.add_modifier(Modifier::REVERSED);
                }
                spans.push(Span::styled(g.to_owned(), style));
                spans.push(Span::raw(" "));
            }
            if selected {
                spans.push(Span::styled(
                    "  <Space> toggles",
                    Style::default().fg(Color::DarkGray),
                ));
            }
            Line::from(spans)
        }

        fn render_fill_gap_preview(&self, area: Rect, draft: &FillGapDraft, buf: &mut Buffer) {
            let mut preview: Vec<Span<'static>> = Vec::new();
            let mut hidden_indices = Vec::new();
            for (i, g) in draft.word.value.graphemes(true).enumerate() {
                if draft.hidden.get(i).copied().unwrap_or(false) {
                    hidden_indices.push(i.to_string());
                    preview.push(Span::styled("..", Style::default().fg(Color::Red).bold()));
                } else {
                    preview.push(Span::raw(g.to_owned()));
                }
            }
            if draft.word.grapheme_len() == 0 {
                preview.push(Span::styled(
                    "(empty)",
                    Style::default().fg(Color::DarkGray),
                ));
            }
            let hidden = if hidden_indices.is_empty() {
                "none".to_owned()
            } else {
                hidden_indices.join(",")
            };
            let lines = vec![
                Line::from(
                    vec![Span::styled(
                        "Preview  ",
                        Style::default().fg(Color::DarkGray),
                    )]
                    .into_iter()
                    .chain(preview)
                    .collect::<Vec<_>>(),
                ),
                Line::from(vec![
                    Span::styled("Hidden   ", Style::default().fg(Color::DarkGray)),
                    Span::styled(hidden, Style::default().fg(Color::Red).bold()),
                ]),
            ];
            let block = Block::bordered()
                .title(Line::from(" Preview "))
                .border_set(border::PLAIN);
            Paragraph::new(Text::from(lines))
                .block(block)
                .render(area, buf);
        }

        fn render_translation_preview(
            &self,
            area: Rect,
            draft: &TranslationDraft,
            buf: &mut Buffer,
        ) {
            let source_lang = draft.fields[0].value.trim();
            let source_word = draft.fields[1].value.trim();
            let target_lang = draft.fields[2].value.trim();
            let target_word = draft.fields[3].value.trim();
            let prompt = if source_word.is_empty() {
                "Translate `…`".to_owned()
            } else {
                format!(
                    "Translate `{source_word}` from {} to {}",
                    if source_lang.is_empty() {
                        "?"
                    } else {
                        source_lang
                    },
                    if target_lang.is_empty() {
                        "?"
                    } else {
                        target_lang
                    },
                )
            };
            let answer = if target_word.is_empty() {
                "(target word)".to_owned()
            } else {
                target_word.to_owned()
            };
            let lines = vec![
                Line::from(vec![
                    Span::styled("Prompt   ", Style::default().fg(Color::DarkGray)),
                    Span::raw(prompt),
                ]),
                Line::from(vec![
                    Span::styled("Answer   ", Style::default().fg(Color::DarkGray)),
                    Span::styled(answer, Style::default().fg(Color::Green).bold()),
                ]),
            ];
            let block = Block::bordered()
                .title(Line::from(" Preview "))
                .border_set(border::PLAIN);
            Paragraph::new(Text::from(lines))
                .block(block)
                .render(area, buf);
        }
    }

    impl Widget for &CreateApp {
        fn render(self, area: Rect, buf: &mut Buffer) {
            match self.screen {
                CreateScreen::Kind => self.render_kind(area, buf),
                CreateScreen::Form => self.render_form(area, buf),
                CreateScreen::Saved => self.render_saved(area, buf),
            }
        }
    }

    /// Run the interactive card-creation wizard.
    pub fn run_create(db: Database) -> color_eyre::Result<()> {
        ratatui::run(|terminal| CreateApp::new(db).run(terminal))?;
        Ok(())
    }

    pub struct App {
        db: Database,
        /// Per-group due/total counts shown on the main menu
        groups: Vec<GroupStats>,
        /// 0 = all groups, otherwise `groups[selected - 1]`
        menu_selected: usize,
        menu_notice: Option<String>,
        queue: Vec<(i64, Nota)>,
        index: usize,
        screen: Screen,
        status: CardStatus,
        query: String,
        query_cursor: usize,
        selected_quality: usize,
        exit: bool,
    }

    impl App {
        pub fn new(db: Database) -> rusqlite::Result<Self> {
            let groups = db.group_stats(today())?;
            Ok(Self {
                db,
                groups,
                menu_selected: 0,
                menu_notice: None,
                queue: Vec::new(),
                index: 0,
                screen: Screen::Menu,
                status: CardStatus::Unsolved,
                query: String::new(),
                query_cursor: 0,
                selected_quality: 3,
                exit: false,
            })
        }

        #[cfg(test)]
        fn with_queue(db: Database, queue: Vec<(i64, Nota)>) -> Self {
            let mut app = Self::new(db).expect("open test database");
            app.queue = queue;
            app.screen = Screen::Answer;
            app
        }

        /// Reload menu counts and keep the selection in range
        fn reload_groups(&mut self) {
            if let Ok(groups) = self.db.group_stats(today()) {
                self.groups = groups;
            }
            self.menu_selected = self.menu_selected.min(self.groups.len());
        }

        /// Load the due queue for the selected menu row
        fn start_review(&mut self) {
            if self.groups.is_empty() {
                self.menu_notice = Some("No cards yet. Add some with `kiokurs create`.".into());
                return;
            }
            let selected = self.menu_selected;
            let (rows, label) = if selected == 0 {
                (self.db.due(today()), "any group".to_owned())
            } else {
                let name = self.groups[selected - 1].name.clone();
                (
                    self.db.due_by_group(today(), &name),
                    format!("group `{name}`"),
                )
            };
            match rows {
                Ok(queue) if queue.is_empty() => {
                    self.menu_notice = Some(format!("Nothing due in {label} today."));
                }
                Ok(queue) => {
                    self.queue = queue;
                    self.index = 0;
                    self.screen = Screen::Answer;
                    self.status = CardStatus::Unsolved;
                    self.query.clear();
                    self.query_cursor = 0;
                    self.selected_quality = 3;
                    self.menu_notice = None;
                }
                Err(e) => self.menu_notice = Some(format!("database error: {e}")),
            }
        }

        /// Abandon the current card and return to the group menu
        fn back_to_menu(&mut self) {
            self.queue.clear();
            self.index = 0;
            self.screen = Screen::Menu;
            self.status = CardStatus::Unsolved;
            self.query.clear();
            self.query_cursor = 0;
            self.selected_quality = 3;
            self.menu_notice = None;
            self.reload_groups();
        }

        fn exit(&mut self) {
            self.exit = true;
        }

        fn current(&self) -> Option<&Nota> {
            self.queue.get(self.index).map(|(_, n)| n)
        }

        /// Byte offset of the grapheme at the current cursor position
        fn grapheme_byte_index(&self) -> usize {
            self.query
                .grapheme_indices(true)
                .map(|(i, _)| i)
                .nth(self.query_cursor)
                .unwrap_or(self.query.len())
        }

        /// Clamp a grapheme cursor position to the query bounds
        fn clamp_query_cursor(&self, pos: usize) -> usize {
            pos.min(self.query.graphemes(true).count())
        }

        fn query_insert(&mut self, letter: char) {
            self.query.insert(self.grapheme_byte_index(), letter);
            self.query_cursor = self.clamp_query_cursor(self.query_cursor + 1);
        }

        fn move_cursor_left(&mut self) {
            self.query_cursor = self.query_cursor.saturating_sub(1);
        }

        fn move_cursor_right(&mut self) {
            self.query_cursor = self.clamp_query_cursor(self.query_cursor + 1);
        }

        /// Remove the grapheme just before the cursor
        fn backspace(&mut self) {
            if self.query_cursor == 0 {
                return;
            }
            let end = self.grapheme_byte_index();
            let start = self
                .query
                .grapheme_indices(true)
                .map(|(i, _)| i)
                .nth(self.query_cursor - 1)
                .unwrap_or(0);
            self.query.replace_range(start..end, "");
            self.query_cursor -= 1;
        }

        /// Remove the grapheme under the cursor
        fn delete(&mut self) {
            let graphemes: Vec<&str> = self.query.graphemes(true).collect();
            if self.query_cursor >= graphemes.len() {
                return;
            }
            let start = self.grapheme_byte_index();
            let end = start + graphemes[self.query_cursor].len();
            self.query.replace_range(start..end, "");
        }

        /// Build the query line with a reverse-video cursor.
        /// Walks grapheme clusters, so a cursor never splits a cluster.
        fn query_line(&self) -> Line<'_> {
            let mut spans: Vec<Span> = Vec::new();
            for (i, g) in self.query.graphemes(true).enumerate() {
                if i == self.query_cursor {
                    // Cursor sits on the grapheme at the current position
                    spans.push(Span::styled(g, Style::default().reversed()));
                } else {
                    spans.push(Span::raw(g));
                }
            }
            // Cursor at the end (also covers an empty query): show a blank block
            if self.query_cursor >= self.query.graphemes(true).count() {
                spans.push(Span::styled(" ", Style::default().reversed()));
            }
            Line::from(spans)
        }

        /// Score the submitted query and move to the grading screen
        fn enter(&mut self) {
            if let Some(nota) = self.current() {
                let correctness = if nota.content().check_answer(self.query.trim()) {
                    Correctness::Right
                } else {
                    Correctness::Wrong
                };
                self.status = CardStatus::Solved(correctness);
                self.screen = Screen::Quality;
                self.selected_quality = 3;
            }
        }

        /// Grade the just-answered nota, persist the SM-2 update and advance
        fn submit_quality(&mut self, quality: usize) {
            let Some((id, nota)) = self.queue.get(self.index) else {
                return;
            };
            if let Some(q) = QUALITIES.get(quality).copied() {
                let mut nota = nota.clone();
                nota.update(q);
                let _ = self.db.update_scheduling(*id, &nota);
            }
            self.index += 1;
            self.screen = Screen::Answer;
            self.status = CardStatus::Unsolved;
            self.query.clear();
            self.query_cursor = 0;
            self.selected_quality = 3;
        }

        fn handle_events(&mut self) -> io::Result<()> {
            match event::read()? {
                Event::Key(key_event) if key_event.kind == KeyEventKind::Press => {
                    self.handle_key_event(key_event)
                }
                _ => {}
            };
            Ok(())
        }

        fn handle_key_event(&mut self, key_event: KeyEvent) {
            match self.screen {
                Screen::Menu => match key_event.code {
                    KeyCode::Up => {
                        self.menu_selected = self.menu_selected.saturating_sub(1);
                    }
                    KeyCode::Down => {
                        self.menu_selected = (self.menu_selected + 1).min(self.groups.len());
                    }
                    KeyCode::Enter => self.start_review(),
                    KeyCode::Esc => self.exit(),
                    _ => {}
                },
                Screen::Answer => match key_event.code {
                    KeyCode::Char(letter) => self.query_insert(letter),
                    KeyCode::Esc => {
                        let finished = self.current().is_none();
                        self.back_to_menu();
                        if finished {
                            self.menu_notice = Some("Review session finished.".into());
                        }
                    }
                    KeyCode::Backspace => self.backspace(),
                    KeyCode::Delete => self.delete(),
                    KeyCode::Enter => self.enter(),
                    KeyCode::Left => self.move_cursor_left(),
                    KeyCode::Right => self.move_cursor_right(),
                    _ => {}
                },
                Screen::Quality => match key_event.code {
                    // Pick a quality directly with its number
                    KeyCode::Char(digit @ '0'..='5') => {
                        self.submit_quality((digit as u8 - b'0') as usize)
                    }
                    KeyCode::Up => {
                        self.selected_quality = self.selected_quality.saturating_sub(1);
                    }
                    KeyCode::Down => {
                        self.selected_quality =
                            (self.selected_quality + 1).min(QUALITIES.len() - 1);
                    }
                    KeyCode::Enter => self.submit_quality(self.selected_quality),
                    // Cancel grading, go back to the query
                    KeyCode::Esc => {
                        self.screen = Screen::Answer;
                        self.status = CardStatus::Unsolved;
                    }
                    _ => {}
                },
            }
        }

        pub fn draw(&self, frame: &mut Frame) {
            frame.render_widget(self, frame.area());
        }

        pub fn run(&mut self, terminal: &mut DefaultTerminal) -> io::Result<()> {
            while !self.exit {
                terminal.draw(|frame| self.draw(frame))?;
                self.handle_events()?;
            }
            Ok(())
        }

        /// Group menu: per-group due/total counts and the current selection
        fn render_menu(&self, area: Rect, buf: &mut Buffer) {
            let [list_area, notice_area] =
                Layout::vertical([Constraint::Min(3), Constraint::Length(2)]).areas(area);

            let label = Style::default().fg(Color::DarkGray);
            let total_due: usize = self.groups.iter().map(|group| group.due).sum();
            let total_cards: usize = self.groups.iter().map(|group| group.total).sum();

            let mut lines = vec![
                Line::from("Choose a group to review".bold()),
                Line::default(),
                Line::from(vec![
                    Span::styled(format!("  {:<25}", "Group"), label),
                    Span::styled(format!("{:>10}", "Due today"), label),
                    Span::styled(format!("{:>8}", "Total"), label),
                ]),
            ];

            let rows = std::iter::once(("All groups".to_owned(), total_due, total_cards)).chain(
                self.groups
                    .iter()
                    .map(|group| (group.name.clone(), group.due, group.total)),
            );
            for (i, (name, due, total)) in rows.enumerate() {
                let selected = i == self.menu_selected;
                let name_style = if selected {
                    Style::default().fg(Color::Cyan).bold()
                } else {
                    Style::default()
                };
                let due_style = if due > 0 {
                    Style::default().fg(Color::Yellow)
                } else {
                    Style::default().fg(Color::DarkGray)
                };
                lines.push(Line::from(vec![
                    Span::styled(
                        format!("{} {name:<25}", if selected { ">" } else { " " }),
                        name_style,
                    ),
                    Span::styled(format!("{due:>10}"), due_style),
                    Span::styled(format!("{total:>8}"), Style::default()),
                ]));
            }

            if self.groups.is_empty() {
                lines.push(Line::default());
                lines.push(
                    Line::from("No cards yet. Add some with `kiokurs create`.").fg(Color::DarkGray),
                );
            }

            Paragraph::new(Text::from(lines)).render(list_area, buf);

            if let Some(notice) = &self.menu_notice {
                Paragraph::new(Line::from(notice.clone()).fg(Color::Yellow))
                    .centered()
                    .render(notice_area, buf);
            }
        }

        /// Card content, centred; text depends on the current status
        fn render_content(&self, area: Rect, nota: &Nota, buf: &mut Buffer) {
            let text = Text::from(Line::from(nota.content().display_content(self.status)));
            Paragraph::new(text).centered().render(area, buf);
        }

        /// Answer screen: card content, task state and the query box
        fn render_answer(&self, area: Rect, nota: &Nota, buf: &mut Buffer) {
            // Card content (grows), task state (single line), query box (3 lines)
            let [content_area, state_area, query_area] = Layout::vertical([
                Constraint::Min(3),
                Constraint::Length(1),
                Constraint::Length(3),
            ])
            .areas(area);

            // 1. Card content, via the Card trait; changes with the card status
            self.render_content(content_area, nota, buf);

            // 2. State of the task, colour-coded
            let (state_text, state_color) = match self.status {
                CardStatus::Unsolved => ("Unsolved", Color::DarkGray),
                CardStatus::Solved(Correctness::Right) => ("Solved correctly", Color::Green),
                CardStatus::Solved(Correctness::Wrong) => ("Solved incorrectly", Color::Red),
            };
            Paragraph::new(Line::from(state_text).fg(state_color))
                .centered()
                .render(state_area, buf);

            // 3. The query in a box, with a visible cursor
            let query_block = Block::bordered().title(Line::from(" Query ").centered());
            Paragraph::new(self.query_line())
                .block(query_block)
                .render(query_area, buf);
        }

        /// Review block: your answer vs the correct answer, with mistakes
        /// highlighted (red, bold) via a grapheme-level diff.
        fn render_compare(&self, area: Rect, nota: &Nota, buf: &mut Buffer) {
            let correct_answer = nota.content().answer();
            let correct: Vec<&str> = correct_answer.graphemes(true).collect();
            let yours: Vec<&str> = self.query.trim().graphemes(true).collect();
            let (yours_match, correct_match) = diff_matches(&yours, &correct);

            let label = Style::default().fg(Color::DarkGray);
            let mut your_spans = vec![Span::styled("Your answer:    ", label)];
            your_spans.extend(diff_spans(&yours, &yours_match));
            let mut correct_spans = vec![Span::styled("Correct answer: ", label)];
            correct_spans.extend(diff_spans(&correct, &correct_match));

            let (title, color) = match self.status {
                CardStatus::Solved(Correctness::Right) => (" Correct ", Color::Green),
                _ => (" Incorrect ", Color::Red),
            };
            let block = Block::bordered()
                .title(Line::from(title).fg(color).centered())
                .border_set(border::PLAIN);
            let text = Text::from(vec![Line::from(your_spans), Line::from(correct_spans)]);
            Paragraph::new(text).block(block).render(area, buf);
        }

        /// Quality screen: solved content, answer review, prompt and the 0..=5 picker
        fn render_quality(&self, area: Rect, nota: &Nota, buf: &mut Buffer) {
            let [content_area, compare_area, prompt_area, list_area] = Layout::vertical([
                Constraint::Min(3),
                Constraint::Length(4),
                Constraint::Length(1),
                Constraint::Length(QUALITIES.len() as u16),
            ])
            .areas(area);

            // 1. Solved card content
            self.render_content(content_area, nota, buf);

            // 2. Your answer vs the correct answer, mistakes highlighted
            self.render_compare(compare_area, nota, buf);

            // 3. Prompt
            Paragraph::new(Line::from("How well did you remember?").bold())
                .centered()
                .render(prompt_area, buf);

            // 4. Quality picker 0..=5
            let lines: Vec<Line> = QUALITIES
                .iter()
                .enumerate()
                .map(|(q, quality)| {
                    let selected = q == self.selected_quality;
                    let marker = if selected { ">" } else { " " };
                    let line = Line::from(format!("{marker} [{q}] {quality}"));
                    if selected { line.bold() } else { line }
                })
                .collect();
            Paragraph::new(Text::from(lines)).render(list_area, buf);
        }
    }

    impl Widget for &App {
        fn render(self, area: Rect, buf: &mut Buffer) {
            // Outer frame with app title and the screen-specific key hints
            let title = Line::from(" Kiokurs ".bold());
            let instructions = match self.screen {
                Screen::Menu => Line::from(vec![
                    " Choose group ".into(),
                    "<↑/↓>".green().bold(),
                    " ".into(),
                    "<Enter>".green().bold(),
                    " Review ".into(),
                    "<Esc>".blue().bold(),
                    " Exit ".into(),
                ]),
                Screen::Answer => Line::from(vec![
                    " Type answer ".into(),
                    "<Enter>".green().bold(),
                    " Submit ".into(),
                    "<Esc>".blue().bold(),
                    " Groups ".into(),
                ]),
                Screen::Quality => Line::from(vec![
                    " Grade ".into(),
                    "<0-5>".green().bold(),
                    " or ".into(),
                    "<↑/↓>".green().bold(),
                    " then ".into(),
                    "<Enter>".blue().bold(),
                    " / ".into(),
                    "<Esc>".blue().bold(),
                    " Back ".into(),
                ]),
            };
            let block = Block::bordered()
                .title(title.centered())
                .title_bottom(instructions.centered())
                .border_set(border::PLAIN);

            let inner = block.inner(area);
            block.render(area, buf);

            if self.screen == Screen::Menu {
                self.render_menu(inner, buf);
                return;
            }

            // Queue exhausted: nothing left to review
            let Some(nota) = self.current() else {
                let done = Paragraph::new(
                    Line::from("All done! Press <Esc> to return to groups".bold()).centered(),
                );
                done.render(inner, buf);
                return;
            };

            match self.screen {
                Screen::Menu => self.render_menu(inner, buf),
                Screen::Answer => self.render_answer(inner, nota, buf),
                Screen::Quality => self.render_quality(inner, nota, buf),
            }
        }
    }

    /// Open the review TUI at the group menu.
    pub fn run(db: Database) -> color_eyre::Result<()> {
        let mut app = App::new(db)?;
        ratatui::run(|terminal| app.run(terminal))?;
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::cards::{CardKind, LetterGap, Translation};
        use crate::database::Database;
        use crate::lang::LangIso;
        use crate::nota::Nota;
        use ratatui::{Terminal, backend::TestBackend};

        #[test]
        fn letter_gap_prompt_shows_choices_and_answers_whole_word() {
            let card = LetterGap::new("аллегория".into(), 1, 2);
            assert_eq!(
                card.display_content(CardStatus::Unsolved),
                "а(л/лл)егория",
                "the prompt must show the two spelling choices"
            );
            assert!(
                card.check_answer("аллегория"),
                "the whole word must be accepted"
            );
            assert!(
                !card.check_answer("алегория"),
                "the alternative spelling is not the stored word"
            );
            assert!(
                !card.check_answer("лл"),
                "the blank alone must not be accepted"
            );
            assert_eq!(card.answer(), "аллегория");
            assert_eq!(card.blank_notation(), "л/лл");

            let single = LetterGap::new("алегория".into(), 1, 1);
            assert_eq!(
                single.display_content(CardStatus::Unsolved),
                "а(л/лл)егория",
                "a one-letter blank must not reveal its length"
            );
            assert!(single.check_answer("алегория"));
            assert!(!single.check_answer("аллегория"));
            assert_eq!(single.answer(), "алегория");
        }

        #[test]
        fn separator_prompt_hides_joined_space_or_hyphen() {
            let hyphen = Separator::new("сколько-нибудь".into(), 7);
            assert_eq!(
                hyphen.display_content(CardStatus::Unsolved),
                "сколько?нибудь"
            );
            assert!(hyphen.check_answer("сколько-нибудь"));
            assert!(!hyphen.check_answer("сколько нибудь"));
            assert!(!hyphen.check_answer("сколька-нибудь"));
            assert_eq!(hyphen.answer(), "сколько-нибудь");
            assert_eq!(
                hyphen.display_content(CardStatus::Solved(Correctness::Right)),
                "сколько-нибудь"
            );

            let space = Separator::new("в виде".into(), 1);
            assert_eq!(space.display_content(CardStatus::Unsolved), "в?виде");
            assert!(space.check_answer("в виде"));
            assert!(!space.check_answer("ввиде"));

            let joined = Separator::new("вконец".into(), 1);
            assert_eq!(joined.display_content(CardStatus::Unsolved), "в?конец");
            assert!(joined.check_answer("вконец"));
            assert!(!joined.check_answer("в конец"));

            let bad = CardKind::Separator(Separator::new("вконец".into(), 0));
            assert!(bad.validate().is_err());
        }

        #[test]
        fn separator_roundtrips_through_database() {
            let path =
                std::env::temp_dir().join(format!("kiokurs_separator_{}.db", std::process::id()));
            let _ = std::fs::remove_file(&path);
            let db = Database::open(&path).unwrap();
            let card = CardKind::Separator(Separator::new("в виде".into(), 1));
            let nota = Nota::new(card, "demo".into());
            let id = db.insert(&nota).unwrap();

            let rows = db.all().unwrap();
            let (stored_id, stored) = rows.iter().find(|(stored_id, _)| *stored_id == id).unwrap();
            assert_eq!(*stored_id, id);
            assert_eq!(stored.content().kind_str(), "separator");
            assert_eq!(
                stored.content().display_content(CardStatus::Unsolved),
                "в?виде"
            );
            assert!(stored.content().check_answer("в виде"));
            assert!(!stored.content().check_answer("ввиде"));
            assert_eq!(stored.content().to_columns().split_at, Some(1));
            let _ = std::fs::remove_file(&path);
        }

        #[test]
        fn create_separator_draft_builds_a_card() {
            let mut draft = SeparatorDraft::default();
            for ch in "сколько-нибудь".chars() {
                draft.answer.insert(ch);
                draft.sync();
            }
            draft.split = 7;
            let (kind, group) = draft.build().unwrap();
            assert_eq!(group, "default");
            assert_eq!(kind.display_content(CardStatus::Unsolved), "сколько?нибудь");
            assert!(kind.check_answer("сколько-нибудь"));
            assert_eq!(kind.answer(), "сколько-нибудь");
        }

        #[test]
        fn review_menu_lists_group_counts_and_filters_queue() {
            let path = std::env::temp_dir().join(format!("kiokurs_menu_{}.db", std::process::id()));
            let _ = std::fs::remove_file(&path);
            let db = Database::open(&path).unwrap();
            db.insert(&Nota::new(
                CardKind::Separator(Separator::new("в виде".into(), 1)),
                "demo".into(),
            ))
            .unwrap();
            db.insert(&Nota::new(
                CardKind::Separator(Separator::new("вконец".into(), 1)),
                "work".into(),
            ))
            .unwrap();
            let mut future = Nota::new(
                CardKind::FillGap(FillGap::new("grapheme".into(), vec![0])),
                "demo".into(),
            );
            future.update(crate::sm2::Quality::Perfect);
            db.insert(&future).unwrap();

            let mut app = App::new(db).unwrap();
            assert_eq!(app.groups.len(), 2, "two groups expected");
            let demo = app
                .groups
                .iter()
                .find(|group| group.name == "demo")
                .unwrap();
            assert_eq!((demo.due, demo.total), (1, 2));
            let work = app
                .groups
                .iter()
                .find(|group| group.name == "work")
                .unwrap();
            assert_eq!((work.due, work.total), (1, 1));

            let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
            terminal.draw(|f| f.render_widget(&app, f.area())).unwrap();
            let content: String = terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .map(|c| c.symbol())
                .collect();
            for text in ["All groups", "demo", "work", "Due today", "Total"] {
                assert!(content.contains(text), "menu is missing `{text}`");
            }

            // Menu row 0 is "All groups"; demo and work follow alphabetically.
            app.menu_selected = 1;
            app.start_review();
            assert_eq!(app.screen, Screen::Answer);
            assert_eq!(app.queue.len(), 1, "only the due demo card is queued");
            assert_eq!(app.queue[0].1.group(), "demo");
            assert!(app.queue[0].1.content().check_answer("в виде"));
            let _ = std::fs::remove_file(&path);
        }

        #[test]
        fn letter_gap_roundtrips_through_database() {
            let path =
                std::env::temp_dir().join(format!("kiokurs_letter_gap_{}.db", std::process::id()));
            let _ = std::fs::remove_file(&path);
            let db = Database::open(&path).unwrap();
            let card = CardKind::LetterGap(LetterGap::new("аллегория".into(), 1, 2));
            let nota = Nota::new(card, "demo".into());
            let id = db.insert(&nota).unwrap();

            let rows = db.all().unwrap();
            let (stored_id, stored) = rows.iter().find(|(stored_id, _)| *stored_id == id).unwrap();
            assert_eq!(*stored_id, id);
            assert_eq!(stored.group(), "demo");
            assert_eq!(
                stored.content().display_content(CardStatus::Unsolved),
                "а(л/лл)егория"
            );
            assert!(!stored.content().check_answer("алегория"));
            assert!(stored.content().check_answer("аллегория"));
            let _ = std::fs::remove_file(&path);
        }

        #[test]
        fn create_letter_gap_draft_builds_a_card() {
            let mut draft = LetterGapDraft::default();
            for ch in "аллегория".chars() {
                draft.word.insert(ch);
            }
            draft.start = 1;
            draft.len = 2;
            let (kind, group) = draft.build().unwrap();
            assert_eq!(group, "default");
            assert!(kind.check_answer("аллегория"));
            assert!(!kind.check_answer("алегория"));
            assert_eq!(kind.display_content(CardStatus::Unsolved), "а(л/лл)егория");
        }

        #[test]
        fn create_tui_saves_a_letter_gap_card() {
            let path =
                std::env::temp_dir().join(format!("kiokurs_create_tui_{}.db", std::process::id()));
            let _ = std::fs::remove_file(&path);
            let db = Database::open(&path).unwrap();
            let mut app = CreateApp::new(db);

            let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
            terminal.draw(|f| f.render_widget(&app, f.area())).unwrap();

            app.open_draft();
            let press = |app: &mut CreateApp, code| {
                app.handle_key_event(KeyEvent::new(code, KeyModifiers::NONE))
            };
            for ch in "аллегория".chars() {
                press(&mut app, KeyCode::Char(ch));
            }
            press(&mut app, KeyCode::Tab); // start
            press(&mut app, KeyCode::Right); // start = 1
            press(&mut app, KeyCode::Tab); // length
            press(&mut app, KeyCode::Right); // length = 2
            press(&mut app, KeyCode::Tab); // group
            press(&mut app, KeyCode::Enter); // save

            assert!(matches!(app.screen, CreateScreen::Saved));
            terminal.draw(|f| f.render_widget(&app, f.area())).unwrap();
            let content: String = terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .map(|c| c.symbol())
                .collect();
            assert!(
                content.contains("Added nota #1"),
                "missing save confirmation"
            );
            drop(app);

            let db = Database::open(&path).unwrap();
            let rows = db.all().unwrap();
            assert_eq!(rows.len(), 1);
            let (_, nota) = &rows[0];
            assert_eq!(nota.content().kind_str(), "letter_gap");
            assert_eq!(
                nota.content().display_content(CardStatus::Unsolved),
                "а(л/лл)егория"
            );
            assert!(!nota.content().check_answer("алегория"));
            assert!(nota.content().check_answer("аллегория"));
            let _ = std::fs::remove_file(&path);
        }

        #[test]
        fn create_tui_saves_a_separator_card() {
            let path = std::env::temp_dir().join(format!(
                "kiokurs_create_separator_{}.db",
                std::process::id()
            ));
            let _ = std::fs::remove_file(&path);
            let db = Database::open(&path).unwrap();
            let mut app = CreateApp::new(db);
            app.selected_kind = 1; // Joined / separate / hyphen
            app.open_draft();

            let press = |app: &mut CreateApp, code| {
                app.handle_key_event(KeyEvent::new(code, KeyModifiers::NONE))
            };
            for ch in "в виде".chars() {
                press(&mut app, KeyCode::Char(ch));
            }
            // The default split (1) is already the space after "в".
            press(&mut app, KeyCode::Tab); // split field
            press(&mut app, KeyCode::Tab); // group field
            press(&mut app, KeyCode::Enter); // save

            assert!(matches!(app.screen, CreateScreen::Saved));
            drop(app);

            let db = Database::open(&path).unwrap();
            let rows = db.all().unwrap();
            assert_eq!(rows.len(), 1);
            let (_, nota) = &rows[0];
            assert_eq!(nota.content().kind_str(), "separator");
            assert_eq!(
                nota.content().display_content(CardStatus::Unsolved),
                "в?виде"
            );
            assert!(nota.content().check_answer("в виде"));
            assert!(!nota.content().check_answer("ввиде"));
            let _ = std::fs::remove_file(&path);
        }

        #[test]
        fn create_fill_gap_and_translation_drafts_build_cards() {
            let mut fill = FillGapDraft::default();
            for ch in "grapheme".chars() {
                fill.word.insert(ch);
            }
            fill.sync();
            for i in [0, 3, 5] {
                fill.cursor = i;
                fill.toggle_current();
            }
            let (kind, group) = fill.build().unwrap();
            assert_eq!(group, "default");
            assert_eq!(kind.display_content(CardStatus::Unsolved), "..ra..h..me");
            assert!(kind.check_answer("grapheme"));

            let mut translation = TranslationDraft::default();
            translation.fields[0] = TextInput::new("EN");
            translation.fields[1] = TextInput::new("hello");
            translation.fields[2] = TextInput::new("es");
            translation.fields[3] = TextInput::new("hola");
            let (kind, group) = translation.build().unwrap();
            assert_eq!(group, "default");
            assert!(kind.check_answer("hola"));
            assert!(!kind.check_answer("hello"));
        }

        #[test]
        fn create_tui_offers_known_groups() {
            let path = std::env::temp_dir()
                .join(format!("kiokurs_create_groups_{}.db", std::process::id()));
            let _ = std::fs::remove_file(&path);
            let db = Database::open(&path).unwrap();
            db.insert(&Nota::new(
                CardKind::LetterGap(LetterGap::new("слово".into(), 0, 1)),
                "work".into(),
            ))
            .unwrap();
            db.insert(&Nota::new(
                CardKind::LetterGap(LetterGap::new("слово".into(), 0, 1)),
                "demo".into(),
            ))
            .unwrap();

            let mut app = CreateApp::new(db);
            assert_eq!(app.groups, vec!["demo".to_owned(), "work".to_owned()]);
            app.open_draft();
            let press = |app: &mut CreateApp, code| {
                app.handle_key_event(KeyEvent::new(code, KeyModifiers::NONE))
            };
            for _ in 0..3 {
                press(&mut app, KeyCode::Tab); // reach the Group field
            }
            press(&mut app, KeyCode::Down);
            let Draft::LetterGap(draft) = app.draft.as_ref().unwrap() else {
                panic!("expected letter-gap draft");
            };
            assert_eq!(draft.group.value, "demo");
            press(&mut app, KeyCode::Down);
            let Draft::LetterGap(draft) = app.draft.as_ref().unwrap() else {
                panic!("expected letter-gap draft");
            };
            assert_eq!(draft.group.value, "work");
            press(&mut app, KeyCode::Up);
            let Draft::LetterGap(draft) = app.draft.as_ref().unwrap() else {
                panic!("expected letter-gap draft");
            };
            assert_eq!(draft.group.value, "demo");
            let _ = std::fs::remove_file(&path);
        }

        #[test]
        fn create_tui_renders_every_form() {
            let path = std::env::temp_dir()
                .join(format!("kiokurs_create_forms_{}.db", std::process::id()));
            let _ = std::fs::remove_file(&path);
            let db = Database::open(&path).unwrap();
            let mut app = CreateApp::new(db);
            let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();

            for (i, _) in CreateKind::ALL.iter().enumerate() {
                app.selected_kind = i;
                app.open_draft();
                assert!(matches!(app.screen, CreateScreen::Form));
                terminal.draw(|f| f.render_widget(&app, f.area())).unwrap();
            }
            let _ = std::fs::remove_file(&path);
        }

        #[test]
        fn compare_shows_your_and_correct_answers() {
            let path = std::env::temp_dir().join(format!("kiokurs_tui_{}.db", std::process::id()));
            let _ = std::fs::remove_file(&path);
            let db = Database::open(&path).unwrap();
            let card = CardKind::Translation(Translation::new(
                "en".parse::<LangIso>().unwrap(),
                "cat".into(),
                "es".parse::<LangIso>().unwrap(),
                "gato".into(),
            ));
            let nota = Nota::new(card, "t".into());
            let mut app = App::with_queue(db, vec![(1, nota)]);
            app.query = "gutto".into();
            app.query_cursor = app.query.graphemes(true).count();
            app.status = CardStatus::Solved(Correctness::Wrong);
            app.screen = Screen::Quality;

            let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
            terminal.draw(|f| f.render_widget(&app, f.area())).unwrap();
            let content: String = terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .map(|c| c.symbol())
                .collect();
            assert!(content.contains("Your answer:"), "missing 'Your answer'");
            assert!(
                content.contains("Correct answer:"),
                "missing 'Correct answer'"
            );
            assert!(content.contains("gato"), "missing correct answer text");
            assert!(content.contains("Incorrect"), "missing status title");
            // Mistakes are flagged red: the extra 'u' typed (not in "gato")
            // and the missed 'a' (present in "gato" but not typed).
            let red = |ch: &str| {
                terminal
                    .backend()
                    .buffer()
                    .content()
                    .iter()
                    .any(|c| c.symbol() == ch && c.fg == Color::Red)
            };
            assert!(red("u"), "extra 'u' mistake should be red");
            assert!(red("a"), "missed 'a' mistake should be red");
            let _ = std::fs::remove_file(&path);
        }
    }
}

fn main() -> color_eyre::Result<()> {
    use clap::Parser;

    color_eyre::install()?;

    let cli = cli_api::Cli::parse();
    let db = database::Database::open(&cli.db)?;

    match cli.command {
        cli_api::Command::Tui => tui_api::run(db)?,
        cli_api::Command::Create => tui_api::run_create(db)?,
        cli_api::Command::Add { card } => match card {
            Some(card) => {
                let nota = card.into_nota();
                if let Err(msg) = nota.content().validate() {
                    color_eyre::eyre::bail!("{msg}");
                }
                let id = db.insert(&nota)?;
                println!("Added nota #{id} (group `{}`)", nota.group());
            }
            None => tui_api::run_create(db)?,
        },
        cli_api::Command::List { group } => {
            let rows = match group {
                Some(g) => db.by_group(&g)?,
                None => db.all()?,
            };
            cli_api::print_notas(&rows);
        }
        cli_api::Command::Due => {
            let today = sm2::today();
            println!("Notas due on {today}:");
            let rows = db.due(today)?;
            cli_api::print_notas(&rows);
        }
        cli_api::Command::Remove { id } => {
            if db.delete(id)? == 0 {
                color_eyre::eyre::bail!("no nota with id {id}");
            }
            println!("Removed nota #{id}");
        }
    }

    Ok(())
}
