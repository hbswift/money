use super::*;
use crate::testutil::TempDir;

fn written(dir: &Path, name: &str) -> Vec<String> {
    std::fs::read_to_string(dir.join(name)).unwrap_or_default().lines().map(str::to_owned).collect()
}

#[test]
fn a_line_is_one_timestamped_line_in_the_file_and_in_memory() {
    let dir = TempDir::new("log");
    let log = Log::file(&dir.0);
    log.line("trash", "moved \u{201c}Home\u{201d}\nto the Trash");
    log.line("store", "listed 2 books");
    log.flush(Duration::from_secs(5));
    let lines = written(&dir.0, FILE);
    assert_eq!(lines.len(), 2, "{lines:?}");
    // `2026-12-12 10:19:03.123 +0100  [trash] …`: a date, a time to the millisecond, the zone.
    let (stamp, rest) = lines[0].split_once("  ").unwrap_or_else(|| panic!("{}", lines[0]));
    assert_eq!(stamp.len(), "2026-12-12 10:19:03.123 +0100".len(), "{stamp}");
    assert!(chrono::DateTime::parse_from_str(stamp, "%Y-%m-%d %H:%M:%S%.3f %z").is_ok(), "{stamp}");
    assert_eq!(rest, "[trash] moved \u{201c}Home\u{201d} to the Trash", "a line break in a message doesn't make two lines");
    assert!(lines[1].ends_with("[store] listed 2 books"));
    assert_eq!(log.recent(), lines);
    assert_eq!(log.path(), Some(dir.0.join(FILE).as_path()));
}

#[test]
fn the_file_is_set_aside_at_a_megabyte_and_only_one_older_file_is_kept() {
    let dir = TempDir::new("log-cap");
    let path = dir.0.join(FILE);
    std::fs::write(&path, vec![b'x'; MAX_BYTES as usize]).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(dir.0.join(OLDER), "the one before that\n").unwrap_or_else(|e| panic!("{e}"));
    let log = Log::file(&dir.0);
    log.line("app", "first line of the new file");
    log.flush(Duration::from_secs(5));
    assert_eq!(dir.files(), [OLDER, FILE]);
    assert_eq!(std::fs::metadata(dir.0.join(OLDER)).map(|m| m.len()).unwrap_or(0), MAX_BYTES, "the full file replaced the older one");
    let lines = written(&dir.0, FILE);
    assert!(lines.len() == 1 && lines[0].ends_with("first line of the new file"), "{lines:?}");
}

#[test]
fn copy_log_has_the_newest_lines_with_the_end_of_the_session_before() {
    let dir = TempDir::new("log-tail");
    let before: String = (0..RECENT + 50).map(|i| format!("old {i}\n")).collect();
    std::fs::write(dir.0.join(FILE), before).unwrap_or_else(|e| panic!("{e}"));
    let log = Log::file(&dir.0);
    log.line("app", "started");
    log.flush(Duration::from_secs(5));
    let recent = log.recent();
    assert_eq!(recent.len(), RECENT);
    assert_eq!(recent[0], "old 51", "the oldest lines fall off");
    assert_eq!(recent[RECENT - 2], format!("old {}", RECENT + 49));
    assert!(recent[RECENT - 1].ends_with("[app] started"));
    assert!(log.recent_text().ends_with("[app] started\n"));
    // Only the newest are kept as more arrive.
    for i in 0..RECENT {
        log.line("app", format!("new {i}"));
    }
    let recent = log.recent();
    assert_eq!(recent.len(), RECENT);
    assert!(recent[0].ends_with("new 0") && recent[RECENT - 1].ends_with(&format!("new {}", RECENT - 1)));
}

#[test]
fn a_log_that_cant_be_written_disturbs_nothing() {
    let dir = TempDir::new("log-nowhere");
    // A file where the folder should be: nothing can be created under it.
    let blocked = dir.0.join("blocked");
    std::fs::write(&blocked, "a file").unwrap_or_else(|e| panic!("{e}"));
    let log = Log::file(&blocked.join("Logs"));
    log.line("app", "still kept in memory");
    log.flush(Duration::from_secs(5));
    assert!(log.has("still kept in memory"));
    assert_eq!(dir.files(), ["blocked"]);
    // And no log at all is no log: nothing kept, nothing written.
    let off = Log::off();
    off.line("app", "dropped");
    off.flush(Duration::from_secs(1));
    assert!(off.recent().is_empty() && off.path().is_none() && off.recent_text().is_empty());
    // A memory log keeps lines and has no file.
    let memory = Log::memory();
    memory.line("app", "kept");
    assert!(memory.has("kept") && memory.path().is_none());
}

#[test]
fn the_log_goes_where_the_system_keeps_app_logs() {
    let env = |pairs: &'static [(&'static str, &'static str)]| move |k: &str| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| std::ffi::OsString::from(v));
    assert_eq!(dir_with(env(&[("HOME", "/Users/you")]), true), Some(PathBuf::from("/Users/you/Library/Logs/Money")));
    assert_eq!(dir_with(env(&[("HOME", "/home/you")]), false), Some(PathBuf::from("/home/you/.local/state/Money")));
    assert_eq!(dir_with(env(&[("HOME", "/home/you"), ("XDG_STATE_HOME", "/var/state")]), false), Some(PathBuf::from("/var/state/Money")));
    // A data folder of the user's choosing takes its log along.
    assert_eq!(dir_with(env(&[("HOME", "/Users/you"), ("MONEY_DATA_DIR", "/tmp/money")]), true), Some(PathBuf::from("/tmp/money/Logs")));
    assert_eq!(dir_with(env(&[]), true), None);
    assert_eq!(dir_with(env(&[("HOME", "")]), false), None);
}
