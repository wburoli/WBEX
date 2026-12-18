use std::path::{Path, PathBuf};

pub const APP_NAME: &str = "WBEX Optimizer";
pub const APP_VER: &str = "1.6";

#[allow(dead_code)]
pub mod ansi {
    pub const RESET: &str = "\x1b[0m";
    pub const BOLD: &str = "\x1b[1m";
    pub const DIM: &str = "\x1b[2m";
    pub const CYAN: &str = "\x1b[36m";
    pub const BCYAN: &str = "\x1b[96m";
    pub const BLUE: &str = "\x1b[34m";
    pub const BBLUE: &str = "\x1b[94m";
    pub const GREEN: &str = "\x1b[32m";
    pub const BGREEN: &str = "\x1b[92m";
    pub const YELLOW: &str = "\x1b[33m";
    pub const BYELLOW: &str = "\x1b[93m";
    pub const RED: &str = "\x1b[31m";
    pub const BRED: &str = "\x1b[91m";
    pub const WHITE: &str = "\x1b[37m";
    pub const BWHITE: &str = "\x1b[97m";
    pub const GRAY: &str = "\x1b[90m";
    pub const BG_HDR: &str = "\x1b[44;97m";
}

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub state_dir: PathBuf,
    pub backup_cmd: PathBuf,
    pub backup_meta: PathBuf,
    pub log_file: PathBuf,
}

impl AppPaths {
    pub fn from_env() -> Self {
        let prog_data = std::env::var("ProgramData")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| r"C:\ProgramData".to_string());
        Self::from_base(Path::new(&prog_data).join("HDD_Performance_Optimizer"))
    }

    pub fn from_base(state_dir: PathBuf) -> Self {
        let backup_cmd = state_dir.join("restore_settings.cmd");
        let backup_meta = state_dir.join("backup_summary.txt");
        let log_file = state_dir.join("optimizer.log");
        Self {
            state_dir,
            backup_cmd,
            backup_meta,
            log_file,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MediaType {
    Hdd,
    Ssd,
    Unspecified,
}

impl MediaType {
    pub fn parse(raw: &str, rpm: u32) -> Self {
        let trimmed = raw.trim();
        if trimmed.eq_ignore_ascii_case("HDD") {
            Self::Hdd
        } else if trimmed.eq_ignore_ascii_case("SSD") {
            Self::Ssd
        } else if rpm > 0 {
            Self::Hdd
        } else {
            Self::Unspecified
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Hdd => "HDD",
            Self::Ssd => "SSD",
            Self::Unspecified => "Unspecified",
        }
    }
}

#[derive(Debug, Clone)]
pub struct DriveInfo {
    pub drive: String,   // e.g. "C:"
    pub letter: String,  // e.g. "C"
    pub label: String,
    pub disk_num: i32,
    pub model: String,
    pub media: MediaType,
    pub bus: String,
    pub rpm: u32,
    pub fs: String,
    pub size_gb: f64,
    pub free_gb: f64,
    pub free_pct: u32,
    pub health: String,
    pub is_sys: bool,
}

impl DriveInfo {
    pub fn role_tag(&self, sys_drive: &str) -> String {
        if self.is_sys {
            format!("OS Boot Volume ({sys_drive})")
        } else {
            "Secondary Data Volume".to_string()
        }
    }
}

#[derive(Debug, Clone)]
pub struct InventorySummary {
    pub drives: Vec<DriveInfo>,
    pub target_idx: usize,
    pub sys_drive: String,
    pub sys_media: String,
    pub has_any_ssd: bool,
}

impl InventorySummary {
    pub fn target(&self) -> &DriveInfo {
        &self.drives[self.target_idx]
    }
}

pub fn system_drive_str() -> String {
    std::env::var("SystemDrive")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(|s| {
            let ch = s.chars().next().unwrap_or('C').to_ascii_uppercase();
            format!("{ch}:")
        })
        .unwrap_or_else(|| "C:".to_string())
}

pub fn clear_screen() {
    print!("\x1b[2J\x1b[H");
}

pub fn draw_header() {
    println!(
        "{}=============================================================================================================={}",
        ansi::BCYAN, ansi::RESET
    );
    println!(
        "{}   HDD PERFORMANCE OPTIMIZER v{}   |   WINDOWS 11 STORAGE TUNING & DIAGNOSTICS SUITE                      {}",
        ansi::BG_HDR, APP_VER, ansi::RESET
    );
    println!(
        "{}=============================================================================================================={}",
        ansi::BCYAN, ansi::RESET
    );
}

pub fn format_target_card(
    target: &DriveInfo,
    sys_drive: &str,
    backup_cmd: &Path,
) -> String {
    let bkp_status = if backup_cmd.exists() {
        format!("{}READY ({}){}", ansi::BGREEN, backup_cmd.display(), ansi::RESET)
    } else {
        format!(
            "{}NO BACKUP YET (Auto-created before first change){}",
            ansi::BYELLOW,
            ansi::RESET
        )
    };

    let media_color = match target.media {
        MediaType::Hdd => ansi::BGREEN,
        MediaType::Ssd => ansi::BYELLOW,
        MediaType::Unspecified => ansi::BCYAN,
    };

    let health_color = if target.health.eq_ignore_ascii_case("Healthy") {
        ansi::BGREEN
    } else if target.health.eq_ignore_ascii_case("Unhealthy") {
        ansi::BRED
    } else {
        ansi::BYELLOW
    };

    let role_tag = target.role_tag(sys_drive);

    let mut out = String::new();
    out.push_str(&format!(
        "  {}ACTIVE TARGET:{} {}{}{} [{}]  |  {}MODEL:{} {}\n",
        ansi::BWHITE,
        ansi::RESET,
        ansi::BCYAN,
        target.drive,
        ansi::RESET,
        target.label,
        ansi::BWHITE,
        ansi::RESET,
        target.model
    ));
    out.push_str(&format!(
        "  {}TYPE / BUS:{}    {}{}{} ({}, {} RPM)  |  {}ROLE:{} {}  |  {}FS:{} {}\n",
        ansi::BWHITE,
        ansi::RESET,
        media_color,
        target.media.as_str(),
        ansi::RESET,
        target.bus,
        target.rpm,
        ansi::BWHITE,
        ansi::RESET,
        role_tag,
        ansi::BWHITE,
        ansi::RESET,
        target.fs
    ));
    out.push_str(&format!(
        "  {}CAPACITY:{}      {:.1} GB total, {:.1} GB free ({}%)  |  {}HEALTH:{} {}{}{}\n",
        ansi::BWHITE,
        ansi::RESET,
        target.size_gb,
        target.free_gb,
        target.free_pct,
        ansi::BWHITE,
        ansi::RESET,
        health_color,
        target.health,
        ansi::RESET
    ));
    out.push_str(&format!(
        "  {}BACKUP STATE:{}  {}\n",
        ansi::BWHITE,
        ansi::RESET,
        bkp_status
    ));

    match target.media {
        MediaType::Ssd => {
            out.push_str(&format!(
                "  {}[!] SSD GUARD ACTIVE: Selected drive is an SSD. Traditional HDD defrag is blocked; TRIM/NTFS/Diag safe.{}\n",
                ansi::BYELLOW, ansi::RESET
            ));
        }
        MediaType::Unspecified => {
            out.push_str(&format!(
                "  {}[i] Note: Controller ({}) hides MediaType. Verify this is a mechanical HDD before defragging.{}\n",
                ansi::CYAN, target.bus, ansi::RESET
            ));
        }
        MediaType::Hdd => {}
    }

    if target.free_pct < 15 {
        out.push_str(&format!(
            "  {}[!] Low free space ({}%). Defragmentation and free-space consolidation perform best with >=15% free.{}\n",
            ansi::BYELLOW, target.free_pct, ansi::RESET
        ));
    }

    out.push_str(&format!(
        "  {}--------------------------------------------------------------------------------------------------------------{}\n",
        ansi::GRAY, ansi::RESET
    ));
    out
}

pub fn truncate_ellipsis(s: &str, max_len: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() > max_len && max_len > 1 {
        let mut t: String = chars[..max_len - 1].iter().collect();
        t.push('~');
        t
    } else {
        s.to_string()
    }
}

pub fn format_drives_table(drives: &[DriveInfo], active_drive: &str) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "{}  {:<3} {:<5} {:<14} {:<26} {:<12} {:<6} {:<5} {:>15} {:<8}{}\n",
        ansi::CYAN,
        "#",
        "Drive",
        "Label",
        "Model",
        "Media",
        "Bus",
        "FS",
        "Size / Free",
        "Health",
        ansi::RESET
    ));
    out.push_str(&format!(
        "  {}{}{}\n",
        ansi::GRAY,
        "-".repeat(104),
        ansi::RESET
    ));
    for (i, d) in drives.iter().enumerate() {
        let idx = i + 1;
        let lbl = truncate_ellipsis(&d.label, 13);
        let mod_name = truncate_ellipsis(&d.model, 25);
        let sz_info = format!("{:.1}G / {:.1}G", d.size_gb, d.free_gb);
        let tag = if d.drive.eq_ignore_ascii_case(active_drive) {
            "*"
        } else {
            " "
        };
        let color = match d.media {
            MediaType::Hdd => ansi::GREEN,
            MediaType::Ssd => ansi::YELLOW,
            MediaType::Unspecified => ansi::WHITE,
        };
        out.push_str(&format!(
            "{} {}{:<3} {:<5} {:<14} {:<26} {:<12} {:<6} {:<5} {:>15} {:<8}{}\n",
            color,
            tag,
            idx,
            d.drive,
            lbl,
            mod_name,
            d.media.as_str(),
            d.bus,
            d.fs,
            sz_info,
            d.health,
            ansi::RESET
        ));
    }
    out
}

pub fn format_help_text() -> String {
    format!(
        "{APP_NAME} v{APP_VER} (WBEX.exe) - Windows 11 Storage Optimization & Diagnostics\n\
\n\
USAGE:\n  \
  WBEX.exe [OPTIONS]\n\
\n\
OPTIONS:\n  \
  -h, --help          Show this help message and exit\n  \
  -s, --status        Show drive inventory, active target card, and storage status non-interactively\n  \
  -d, --drive <DRV>   Pre-select target drive letter (e.g. C or D:)\n  \
      --no-elevate    Skip automatic UAC administrator elevation prompt\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_type_parse_handles_rpm_fallback() {
        assert_eq!(MediaType::parse("HDD", 0), MediaType::Hdd);
        assert_eq!(MediaType::parse("ssd", 0), MediaType::Ssd);
        assert_eq!(MediaType::parse("Unspecified", 7200), MediaType::Hdd);
        assert_eq!(MediaType::parse("Unspecified", 0), MediaType::Unspecified);
    }

    #[test]
    fn help_text_includes_required_flags() {
        let help = format_help_text();
        assert!(help.contains("--help"));
        assert!(help.contains("--status"));
        assert!(help.contains("--no-elevate"));
        assert!(help.contains("--drive"));
    }

    #[test]
    fn target_card_renders_ssd_guard_and_low_space_warning() {
        let drv = DriveInfo {
            drive: "D:".into(),
            letter: "D".into(),
            label: "Games".into(),
            disk_num: 1,
            model: "Samsung SSD 980".into(),
            media: MediaType::Ssd,
            bus: "NVMe".into(),
            rpm: 0,
            fs: "NTFS".into(),
            size_gb: 931.5,
            free_gb: 90.0,
            free_pct: 10,
            health: "Healthy".into(),
            is_sys: false,
        };
        let card = format_target_card(&drv, "C:", Path::new(r"C:\nonexistent\restore_settings.cmd"));
        assert!(card.contains("D:"));
        assert!(card.contains("Samsung SSD 980"));
        assert!(card.contains("SSD GUARD ACTIVE"));
        assert!(card.contains("Low free space (10%)"));
        assert!(card.contains("Secondary Data Volume"));
        assert!(card.contains("NO BACKUP YET"));
    }

    #[test]
    fn drives_table_marks_active_drive() {
        let drives = vec![
            DriveInfo {
                drive: "C:".into(),
                letter: "C".into(),
                label: "Windows".into(),
                disk_num: 0,
                model: "Micron SSD".into(),
                media: MediaType::Ssd,
                bus: "SATA".into(),
                rpm: 0,
                fs: "NTFS".into(),
                size_gb: 238.0,
                free_gb: 100.0,
                free_pct: 42,
                health: "Healthy".into(),
                is_sys: true,
            },
            DriveInfo {
                drive: "D:".into(),
                letter: "D".into(),
                label: "Data".into(),
                disk_num: 1,
                model: "Seagate ST1000".into(),
                media: MediaType::Hdd,
                bus: "SATA".into(),
                rpm: 7200,
                fs: "NTFS".into(),
                size_gb: 931.5,
                free_gb: 500.0,
                free_pct: 54,
                health: "Healthy".into(),
                is_sys: false,
            },
        ];
        let table = format_drives_table(&drives, "D:");
        assert!(table.contains("*2 "));
        assert!(table.contains(" 1 "));
        assert!(table.contains("Seagate ST1000"));
    }
}
