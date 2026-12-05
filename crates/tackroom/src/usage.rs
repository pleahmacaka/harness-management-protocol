#[derive(Debug, Clone, PartialEq)]
pub struct Usage {
    pub windows: Vec<UsageWindow>,
    pub cost: Option<Cost>,
    pub fetched_at: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct UsageWindow {
    pub kind: WindowKind,
    pub used_percent: f32,
    pub resets_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WindowKind {
    Session,
    Weekly,
    WeeklyModel(String),
    Minutes(u64),
}

impl WindowKind {
    pub fn from_minutes(minutes: u64) -> Self {
        match minutes {
            300 => WindowKind::Session,
            10080 => WindowKind::Weekly,
            _ => WindowKind::Minutes(minutes),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Cost {
    pub usd: f64,
    pub tokens: u64,
    pub since: i64,
}

pub(crate) fn now() -> i64 {
    jiff::Timestamp::now().as_second()
}

pub(crate) fn parse_timestamp(text: &str) -> Option<i64> {
    text.parse::<jiff::Timestamp>().ok().map(|t| t.as_second())
}
