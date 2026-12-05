use owo_colors::OwoColorize;
use similar::{ChangeTag, TextDiff};

use crate::i18n::Lang;

/// Line-level insertion/deletion counts for a file diff.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LineStats {
    pub insertions: usize,
    pub deletions: usize,
}

/// Checks whether a byte slice looks like binary data (contains NUL byte or invalid UTF-8).
pub fn is_binary(data: &[u8]) -> bool {
    data.contains(&0) || std::str::from_utf8(data).is_err()
}

/// Counts line insertions and deletions between `old` and `new` byte slices.
/// Binary files return (0, 0) line stats.
pub fn compute_line_stats(old: &[u8], new: &[u8]) -> LineStats {
    if is_binary(old) || is_binary(new) {
        return LineStats::default();
    }

    let old_text = std::str::from_utf8(old).unwrap_or_default();
    let new_text = std::str::from_utf8(new).unwrap_or_default();

    let diff = TextDiff::from_lines(old_text, new_text);
    let mut stats = LineStats::default();

    for change in diff.iter_all_changes() {
        match change.tag() {
            ChangeTag::Insert => stats.insertions += 1,
            ChangeTag::Delete => stats.deletions += 1,
            ChangeTag::Equal => {}
        }
    }

    stats
}

/// Formats a colored unified-style line diff for a single file.
pub fn format_file_diff(path: &str, old: Option<&[u8]>, new: Option<&[u8]>, lang: Lang) -> String {
    let mut out = String::new();

    let header_tag = match (old, new) {
        (None, Some(_)) => format!("{} {}", lang.t("[добавлен]", "[added]").green().bold(), path.bold()),
        (Some(_), None) => format!("{} {}", lang.t("[удалён]", "[deleted]").red().bold(), path.bold()),
        (Some(_), Some(_)) => format!("{} {}", lang.t("[изменён]", "[modified]").yellow().bold(), path.bold()),
        (None, None) => return out,
    };

    out.push_str(&format!("{}\n", "─".repeat(60).dimmed()));
    out.push_str(&format!("{header_tag}\n"));

    let old_bytes = old.unwrap_or(&[]);
    let new_bytes = new.unwrap_or(&[]);

    if is_binary(old_bytes) || is_binary(new_bytes) {
        out.push_str(&format!(
            "  {}\n",
            lang.t(
                "Бинарный файл изменён (построчный diff недоступен)",
                "Binary file changed (line-by-line diff unavailable)"
            )
            .dimmed()
        ));
        return out;
    }

    let old_text = std::str::from_utf8(old_bytes).unwrap_or_default();
    let new_text = std::str::from_utf8(new_bytes).unwrap_or_default();

    let diff = TextDiff::from_lines(old_text, new_text);

    for group in diff.grouped_ops(3) {
        if let (Some(first), Some(last)) = (group.first(), group.last()) {
            let old_start = first.old_range().start + 1;
            let old_len = last.old_range().end - first.old_range().start;
            let new_start = first.new_range().start + 1;
            let new_len = last.new_range().end - first.new_range().start;
            out.push_str(&format!(
                "{}\n",
                format!("@@ -{old_start},{old_len} +{new_start},{new_len} @@").cyan()
            ));
        }

        for op in &group {
            for change in diff.iter_changes(op) {
                let value = change.value().trim_end_matches('\n');
                match change.tag() {
                    ChangeTag::Delete => {
                        let line_num = change
                            .old_index()
                            .map(|i| format!("{:>4}", i + 1))
                            .unwrap_or_else(|| "    ".to_string());
                        out.push_str(&format!(
                            "{} {} {}\n",
                            line_num.dimmed(),
                            "-".red().bold(),
                            value.red()
                        ));
                    }
                    ChangeTag::Insert => {
                        let line_num = change
                            .new_index()
                            .map(|i| format!("{:>4}", i + 1))
                            .unwrap_or_else(|| "    ".to_string());
                        out.push_str(&format!(
                            "{} {} {}\n",
                            line_num.dimmed(),
                            "+".green().bold(),
                            value.green()
                        ));
                    }
                    ChangeTag::Equal => {
                        let line_num = change
                            .new_index()
                            .map(|i| format!("{:>4}", i + 1))
                            .unwrap_or_else(|| "    ".to_string());
                        out.push_str(&format!("{}   {}\n", line_num.dimmed(), value));
                    }
                }
            }
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_line_stats_for_text_and_binary() {
        let stats = compute_line_stats(b"a\nb\nc\n", b"a\nB\nc\nd\n");
        assert_eq!(stats, LineStats { insertions: 2, deletions: 1 });

        let bin_stats = compute_line_stats(&[0, 1, 2], &[0, 3, 4]);
        assert_eq!(bin_stats, LineStats::default());
        assert!(is_binary(&[0, 1, 2]));
        assert!(!is_binary(b"hello world"));
    }
}
