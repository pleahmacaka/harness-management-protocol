/// Rate limit windows and cost of one account at one moment.
#[derive(Debug, Clone, PartialEq)]
pub struct Usage {
    /// Rate limit windows, such as the 5 hour session and the weekly limit.
    pub windows: Vec<UsageWindow>,
    /// Spending, for harnesses that bill per token.
    pub cost: Option<Cost>,
    /// When the numbers were read, in Unix seconds.
    pub fetched_at: i64,
}

impl Usage {
    /// The window of the given kind, if the harness reported one.
    pub fn window(&self, kind: &WindowKind) -> Option<&UsageWindow> {
        self.windows.iter().find(|w| w.kind == *kind)
    }
}

/// One rate limit window.
#[derive(Debug, Clone, PartialEq)]
pub struct UsageWindow {
    /// Which window this is.
    pub kind: WindowKind,
    /// Share of the limit already used, from 0 to 100.
    pub used_percent: f32,
    /// When the window resets, in Unix seconds.
    pub resets_at: Option<i64>,
}

/// Length and scope of a rate limit window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WindowKind {
    /// The 5 hour window.
    Session,
    /// The 7 day window across all models.
    Weekly,
    /// The 7 day window of one model family, such as `opus`.
    WeeklyModel(String),
    /// Any other window length.
    Other {
        /// Short length label, such as `1d` or `30m`.
        label: String,
        /// Window length in seconds.
        secs: u64,
    },
}

impl WindowKind {
    /// Classifies a window by its length in minutes.
    pub fn from_minutes(minutes: u64) -> Self {
        match minutes {
            300 => WindowKind::Session,
            10080 => WindowKind::Weekly,
            _ => WindowKind::Other {
                label: duration_label(minutes),
                secs: minutes * 60,
            },
        }
    }
}

/// Money and tokens spent since a point in time.
#[derive(Debug, Clone, PartialEq)]
pub struct Cost {
    /// Currency of `amount`.
    pub currency: Currency,
    /// Amount spent.
    pub amount: f64,
    /// Tokens used.
    pub tokens: TokenCount,
    /// Start of the period, in Unix seconds.
    pub since: i64,
}

/// Currency of a [`Cost`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Currency {
    /// US dollar.
    Usd,
}

/// Tokens used, by kind.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TokenCount {
    /// Prompt tokens.
    pub input: u64,
    /// Completion tokens.
    pub output: u64,
    /// Reasoning tokens.
    pub reasoning: u64,
    /// Prompt tokens read from cache.
    pub cache_read: u64,
    /// Prompt tokens written to cache.
    pub cache_write: u64,
}

pub(crate) fn now() -> i64 {
    jiff::Timestamp::now().as_second()
}

pub(crate) fn parse_timestamp(text: &str) -> Option<i64> {
    text.parse::<jiff::Timestamp>().ok().map(|t| t.as_second())
}

fn duration_label(minutes: u64) -> String {
    match minutes {
        m if m % 1440 == 0 => format!("{}d", m / 1440),
        m if m % 60 == 0 => format!("{}h", m / 60),
        m => format!("{m}m"),
    }
}
