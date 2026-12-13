//! Formatting helpers for views.

use std::time::{SystemTime, UNIX_EPOCH};

/// "3 minutes ago", "2 days ago", from an ISO 8601 date such as
/// `2026-01-03T00:52:33Z`. Falls back to the date itself.
pub fn relative_time(iso: &str) -> String {
    let Some(then) = parse_iso8601(iso) else {
        return iso.to_owned();
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(then);
    if then <= 86_400 {
        // The CLI reports `1970-01-01` for unknown dates.
        return "—".into();
    }
    let secs = (now - then).max(0);
    let (n, unit) = match secs {
        0..60 => return "just now".into(),
        60..3_600 => (secs / 60, "minute"),
        3_600..86_400 => (secs / 3_600, "hour"),
        86_400..2_592_000 => (secs / 86_400, "day"),
        2_592_000..31_536_000 => (secs / 2_592_000, "month"),
        _ => (secs / 31_536_000, "year"),
    };
    format!("{n} {unit}{} ago", if n == 1 { "" } else { "s" })
}

/// Seconds since the Unix epoch.
fn parse_iso8601(s: &str) -> Option<i64> {
    let s = s.trim();
    let (date, time) = s.split_once('T')?;
    let mut d = date.split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    let time = time.trim_end_matches('Z');
    let time = time.split(['+', '.']).next()?;
    let mut t = time.split(':').map(|p| p.parse::<i64>().ok());
    let (h, min, sec) = (t.next()??, t.next()??, t.next().flatten().unwrap_or(0));
    // Days from civil (Howard Hinnant's algorithm).
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + h * 3_600 + min * 60 + sec)
}

/// Compares image references the way registries do: `nginx`,
/// `nginx:latest` and `docker.io/library/nginx:latest` are the same image.
pub fn normalize_ref(reference: &str) -> String {
    let mut r = reference.trim();
    r = r.strip_prefix("docker.io/").unwrap_or(r);
    r = r.strip_prefix("library/").unwrap_or(r);
    let name_part = r.rsplit('/').next().unwrap_or(r);
    if name_part.contains(':') || r.contains('@') {
        r.to_owned()
    } else {
        format!("{r}:latest")
    }
}

pub fn pretty_json(value: &serde_json::Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_default()
}

/// "1.2 s", "3 min".
pub fn duration(d: std::time::Duration) -> String {
    let s = d.as_secs_f64();
    if s < 1.0 {
        format!("{:.0} ms", s * 1000.0)
    } else if s < 60.0 {
        format!("{s:.1} s")
    } else {
        format!("{:.0} min", s / 60.0)
    }
}

/// Shortens a long hex ID for display.
pub fn short_id(id: &str) -> &str {
    let id = id.trim_start_matches("sha256:");
    &id[..id.len().min(12)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_iso_dates() {
        assert_eq!(parse_iso8601("1970-01-02T00:00:00Z"), Some(86_400));
        assert_eq!(parse_iso8601("2026-01-03T00:52:33Z"), Some(1_767_401_553));
        assert_eq!(relative_time("1970-01-01T00:00:00Z"), "—");
    }

    #[test]
    fn image_references_compare_like_registries() {
        assert_eq!(normalize_ref("docker.io/library/nginx:latest"), normalize_ref("nginx"));
        assert_eq!(normalize_ref("docker.io/excalith/start-page:latest"), "excalith/start-page:latest");
        assert_eq!(normalize_ref("localhost:5000/app"), "localhost:5000/app:latest");
        assert_ne!(normalize_ref("nginx:1.27"), normalize_ref("nginx"));
    }
}
