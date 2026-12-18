mod backup;
mod inventory;
mod logging;
mod models;
mod modules;
mod win32;

use std::process;
use std::thread;
use std::time::Duration;

use inventory::detect_inventory;
use logging::{ensure_log_initialized, log_msg};
use models::{ansi, clear_screen, draw_header, format_help_text, format_target_card, AppPaths};
use modules::{
    diag_benchmark, diag_chkdsk, diag_health, opt_background_io, opt_defrag, opt_ntfs, opt_power,
    opt_quick_all, pause_prompt, print_non_interactive_status, prompt_line, restore_settings,
    select_drive, view_log,
};
use win32::{is_elevated, relaunch_elevated, setup_console};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CliArgs {
    pub help: bool,
    pub status: bool,
    pub no_elevate: bool,
    pub drive: Option<String>,
}

pub fn parse_cli_args<I>(args: I) -> Result<CliArgs, String>
where
    I: IntoIterator<Item = String>,
{
    let mut parsed = CliArgs::default();
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "-h" | "--help" | "/?" => parsed.help = true,
            "-s" | "--status" => parsed.status = true,
            "--no-elevate" => parsed.no_elevate = true,
            "-d" | "--drive" => {
                let val = iter
                    .next()
                    .ok_or_else(|| format!("Option {arg} requires a drive letter (e.g. C or D:)"))?;
                parsed.drive = Some(val);
            }
            _ if arg.starts_with("--drive=") => {
                let val = arg.trim_start_matches("--drive=").trim();
                if val.is_empty() {
                    return Err("Option --drive= requires a non-empty drive letter".to_string());
                }
                parsed.drive = Some(val.to_string());
            }
            other => {
                return Err(format!("Unknown argument: {other}\nUse --help for usage."));
            }
        }
    }
    Ok(parsed)
}

fn main() {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    let cli = match parse_cli_args(raw_args.clone()) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("[X] {e}");
            process::exit(2);
        }
    };

    if cli.help {
        print!("{}", format_help_text());
        return;
    }

    let elevated = is_elevated();

    // Auto-elevate only in interactive mode unless --no-elevate is specified.
    if !cli.status && !cli.no_elevate && !elevated {
        let _ = setup_console("WBEX - HDD Performance Optimizer v1.6 - Windows 11", 114, 40, false);
        println!();
        println!(
            "  {}[!] Administrator privileges are required to query storage counters,{}",
            ansi::BYELLOW, ansi::RESET
        );
        println!("      modify NTFS/power settings, and run defragmentation/diagnostics.");
        println!("  {}[*] Requesting UAC elevation...{}", ansi::BCYAN, ansi::RESET);

        match std::env::current_exe() {
            Ok(exe) => match relaunch_elevated(&exe, &raw_args) {
                Ok(()) => process::exit(0),
                Err(err) => {
                    println!(
                        "  {}[X] Elevation was cancelled or failed ({err}).{}",
                        ansi::BRED, ansi::RESET
                    );
                    pause_prompt();
                    process::exit(1);
                }
            },
            Err(err) => {
                println!(
                    "  {}[X] Unable to locate current executable: {err}{}",
                    ansi::BRED, ansi::RESET
                );
                pause_prompt();
                process::exit(1);
            }
        }
    }

    let interactive = !cli.status;
    let _ = setup_console(
        "WBEX - HDD Performance Optimizer v1.6 - Windows 11",
        114,
        40,
        interactive,
    );

    let paths = AppPaths::from_env();

    if cli.status {
        match detect_inventory(cli.drive.as_deref()) {
            Ok(inv) => {
                print_non_interactive_status(&inv, &paths, elevated);
                return;
            }
            Err(e) => {
                eprintln!("[X] Drive detection failed: {e}");
                process::exit(1);
            }
        }
    }

    ensure_log_initialized(&paths.state_dir, &paths.log_file);

    clear_screen();
    draw_header();
    if !elevated {
        println!(
            "  {}[!] Running with --no-elevate (non-admin). Some system settings/counters may require admin rights.{}",
            ansi::BYELLOW, ansi::RESET
        );
    }
    println!(
        "  {}[*] Scanning physical disks, partitions, and volumes...{}",
        ansi::BCYAN, ansi::RESET
    );

    let mut inv = match detect_inventory(cli.drive.as_deref()) {
        Ok(inv) => inv,
        Err(e) => {
            println!("  {}[X] {e}{}", ansi::BRED, ansi::RESET);
            pause_prompt();
            process::exit(1);
        }
    };

    {
        let t = inv.target();
        log_msg(
            &paths.log_file,
            &format!(
                "Session started. Auto-selected target: {} ({}, Media={}, Bus={})",
                t.drive,
                t.model,
                t.media.as_str(),
                t.bus
            ),
        );
    }

    loop {
        clear_screen();
        draw_header();
        print!(
            "{}",
            format_target_card(inv.target(), &inv.sys_drive, &paths.backup_cmd)
        );
        println!();

        println!("  {}OPTIMIZATION MODULES{}", ansi::BWHITE, ansi::RESET);
        println!(
            "  {}[1]{} Quick All-in-One Safe HDD Optimization {}(Recommended){}",
            ansi::BGREEN, ansi::RESET, ansi::DIM, ansi::RESET
        );
        println!(
            "  {}[2]{} Intelligent Defragmentation & Free-Space Consolidation",
            ansi::BCYAN, ansi::RESET
        );
        println!(
            "  {}[3]{} NTFS File System & Metadata I/O Tuning",
            ansi::BCYAN, ansi::RESET
        );
        println!(
            "  {}[4]{} HDD Power & Spin-Down Latency Optimization {}(APM / Disk Idle){}",
            ansi::BCYAN, ansi::RESET, ansi::DIM, ansi::RESET
        );
        println!(
            "  {}[5]{} Background Disk Thrashing & 100% Disk Usage Reducer",
            ansi::BCYAN, ansi::RESET
        );
        println!();
        println!("  {}DIAGNOSTICS & MAINTENANCE{}", ansi::BWHITE, ansi::RESET);
        println!(
            "  {}[6]{} HDD Health, S.M.A.R.T. & Live I/O Latency Diagnostics",
            ansi::BYELLOW, ansi::RESET
        );
        println!(
            "  {}[7]{} HDD Read/Write Speed & Seek Latency Benchmark {}(WinSAT){}",
            ansi::BYELLOW, ansi::RESET, ansi::DIM, ansi::RESET
        );
        println!(
            "  {}[8]{} Online File System Integrity Scan {}(CHKDSK /scan){}",
            ansi::BYELLOW, ansi::RESET, ansi::DIM, ansi::RESET
        );
        println!();
        println!("  {}SYSTEM & RECOVERY{}", ansi::BWHITE, ansi::RESET);
        println!(
            "  {}[9]{} Select / Switch Target Drive",
            ansi::WHITE, ansi::RESET
        );
        println!(
            "  {}[R]{} Restore All Settings to Original Backup State",
            ansi::BRED, ansi::RESET
        );
        println!(
            "  {}[L]{} View Optimization Audit Log",
            ansi::GRAY, ansi::RESET
        );
        println!("  {}[0]{} Exit", ansi::GRAY, ansi::RESET);
        println!();
        println!(
            "  {}----------------------------------------------------------------------------------------------------------{}",
            ansi::GRAY, ansi::RESET
        );

        let choice = prompt_line(&format!(
            "  {}Select an option [0-9, R, L]: {}",
            ansi::BCYAN, ansi::RESET
        ));
        if choice.is_empty() {
            continue;
        }

        match choice.to_ascii_uppercase().as_str() {
            "1" => opt_quick_all(&inv, &paths),
            "2" => opt_defrag(&inv, &paths),
            "3" => opt_ntfs(&inv, &paths),
            "4" => opt_power(&inv, &paths),
            "5" => opt_background_io(&inv, &paths),
            "6" => diag_health(&inv, &paths),
            "7" => diag_benchmark(&inv, &paths),
            "8" => diag_chkdsk(&inv, &paths),
            "9" => select_drive(&mut inv, &paths),
            "R" => restore_settings(&inv, &paths),
            "L" => view_log(&paths),
            "0" => {
                log_msg(&paths.log_file, "Session ended cleanly.");
                println!();
                println!(
                    "  {}Goodbye! All changes are logged in {}{}",
                    ansi::BCYAN,
                    paths.log_file.display(),
                    ansi::RESET
                );
                println!();
                return;
            }
            _ => {
                println!();
                println!(
                    "  {}[!] Invalid selection. Please choose a valid menu key.{}",
                    ansi::RED, ansi::RESET
                );
                thread::sleep(Duration::from_secs(2));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_cli_flags() {
        let args = parse_cli_args(vec![
            "--no-elevate".into(),
            "--status".into(),
            "--drive".into(),
            "D:".into(),
        ])
        .unwrap();
        assert!(args.no_elevate);
        assert!(args.status);
        assert!(!args.help);
        assert_eq!(args.drive.as_deref(), Some("D:"));

        let eq_args = parse_cli_args(vec!["--drive=c".into(), "-h".into()]).unwrap();
        assert!(eq_args.help);
        assert_eq!(eq_args.drive.as_deref(), Some("c"));
    }

    #[test]
    fn rejects_unknown_or_incomplete_cli_flags() {
        assert!(parse_cli_args(vec!["--bogus".into()]).is_err());
        assert!(parse_cli_args(vec!["--drive".into()]).is_err());
        assert!(parse_cli_args(vec!["--drive=".into()]).is_err());
    }
}
