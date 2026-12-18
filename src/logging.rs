use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

#[repr(C)]
#[derive(Default)]
struct SYSTEMTIME {
    w_year: u16,
    w_month: u16,
    w_day_of_week: u16,
    w_day: u16,
    w_hour: u16,
    w_minute: u16,
    w_second: u16,
    w_milliseconds: u16,
}

#[link(name = "kernel32")]
extern "system" {
    fn GetLocalTime(lpSystemTime: *mut SYSTEMTIME);
}

pub fn local_timestamp() -> String {
    let mut st = SYSTEMTIME::default();
    unsafe { GetLocalTime(&mut st) };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        st.w_year, st.w_month, st.w_day, st.w_hour, st.w_minute, st.w_second
    )
}

pub fn ensure_log_initialized(state_dir: &Path, log_file: &Path) {
    let _ = fs::create_dir_all(state_dir);
    if !log_file.exists() {
        if let Ok(mut f) = OpenOptions::new().create(true).write(true).open(log_file) {
            let ts = local_timestamp();
            let _ = writeln!(
                f,
                "============================================================================"
            );
            let _ = writeln!(
                f,
                " HDD Performance Optimizer Audit Log - Initialized {ts}"
            );
            let _ = writeln!(
                f,
                "============================================================================"
            );
        }
    }
}

pub fn log_msg(log_file: &Path, msg: &str) {
    if let Some(parent) = log_file.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(log_file) {
        let ts = local_timestamp();
        let _ = writeln!(f, "[{ts}] {msg}");
    }
}

pub fn read_log_tail(log_file: &Path, max_lines: usize) -> Vec<String> {
    match fs::read_to_string(log_file) {
        Ok(content) => {
            let lines: Vec<String> = content.lines().map(|l| l.to_string()).collect();
            let start = lines.len().saturating_sub(max_lines);
            lines[start..].to_vec()
        }
        Err(_) => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamp_has_expected_format() {
        let ts = local_timestamp();
        assert_eq!(ts.len(), 19);
        assert_eq!(&ts[4..5], "-");
        assert_eq!(&ts[7..8], "-");
        assert_eq!(&ts[10..11], " ");
        assert_eq!(&ts[13..14], ":");
        assert_eq!(&ts[16..17], ":");
    }

    #[test]
    fn log_tail_returns_last_n_lines() {
        let tmp = std::env::temp_dir().join("wbex_test_log.txt");
        let _ = fs::remove_file(&tmp);
        ensure_log_initialized(tmp.parent().unwrap(), &tmp);
        for i in 1..=10 {
            log_msg(&tmp, &format!("Entry {i}"));
        }
        let tail = read_log_tail(&tmp, 5);
        assert_eq!(tail.len(), 5);
        assert!(tail.last().unwrap().contains("Entry 10"));
        let _ = fs::remove_file(&tmp);
    }
}
