/// A local time to the minute, for `CLOSED:` and log lines. `weekday` 0 = Monday.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp {
    pub year: i32,
    pub month: u8,
    pub day: u8,
    pub weekday: u8,
    pub hour: u8,
    pub minute: u8,
}

impl Stamp {
    /// `[2026-11-19 Thu 14:03]`, with English day names.
    pub fn inactive(&self) -> String {
        const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
        format!(
            "[{:04}-{:02}-{:02} {} {:02}:{:02}]",
            self.year,
            self.month,
            self.day,
            DAYS[self.weekday as usize % 7],
            self.hour,
            self.minute
        )
    }
}
