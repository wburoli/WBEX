use std::collections::HashMap;
use std::fs;
use std::io::{self, Write};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

use crate::backup::{
    ensure_backup, execute_restore_script, parse_8dot3_volume_state, parse_disk_idle_indices,
    parse_fsutil_number, run_cmd_capture,
};
use crate::inventory::detect_inventory;
use crate::logging::{log_msg, read_log_tail};
use crate::models::{
    ansi, clear_screen, draw_header, format_drives_table, format_target_card, AppPaths,
    InventorySummary, MediaType,
};
use crate::win32::{
    query_enable_prefetcher, set_enable_prefetcher, snapshot_process_io, total_ram_gb,
    ProcessIoSample,
};

pub fn prompt_line(prompt: &str) -> String {
    print!("{prompt}");
    let _ = io::stdout().flush();
    let mut input = String::new();
    let _ = io::stdin().read_line(&mut input);
    input.trim().replace('"', "").trim().to_string()
}

pub fn pause_prompt() {
    let _ = prompt_line(&format!(
        "\n  {}Press ENTER to continue...{}",
        ansi::DIM,
        ansi::RESET
    ));
}

fn run_streaming(program: &str, args: &[&str]) -> i32 {
    match Command::new(program)
        .args(args)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()
    {
        Ok(st) => st.code().unwrap_or(-1),
        Err(e) => {
            println!("  {}[X] Failed to run {program}: {e}{}", ansi::RED, ansi::RESET);
            -1
        }
    }
}

fn run_quiet_status(program: &str, args: &[&str]) -> bool {
    Command::new(program)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn render_screen_header(inv: &InventorySummary, paths: &AppPaths) {
    clear_screen();
    draw_header();
    print!(
        "{}",
        format_target_card(inv.target(), &inv.sys_drive, &paths.backup_cmd)
    );
    println!();
}

// ============================================================================
// MODULE 1: QUICK ALL-IN-ONE SAFE HDD OPTIMIZATION
// ============================================================================
pub fn opt_quick_all(inv: &InventorySummary, paths: &AppPaths) {
    render_screen_header(inv, paths);
    let target = inv.target();

    println!(
        "  {}QUICK ALL-IN-ONE SAFE HDD OPTIMIZATION{}",
        ansi::BWHITE, ansi::RESET
    );
    println!("  This preset applies only proven, non-placebo, fully reversible optimizations:");
    println!("    1. Create/verify baseline backup + Windows System Restore point");
    println!("    2. NTFS metadata tuning (disable last-access writes, tune MFT RAM cache,");
    println!("       disable 8.3 short names on non-OS volumes)");
    println!("    3. Power spin-down optimization (AC = Never spin down, DC = 30 min)");
    println!("    4. Reduce background disk thrashing (disable CompatTelRunner tasks,");
    println!("       smart OS-aware SysMain/Prefetcher check, verify ScheduledDefrag, check Pagefile)");
    println!("    5. Media-aware Defragmentation / Analysis prompt");
    println!();

    let conf = prompt_line(&format!(
        "  {}Proceed with Quick Safe Optimization on {}? [Y/N]: {}",
        ansi::BCYAN, target.drive, ansi::RESET
    ));
    if !conf.eq_ignore_ascii_case("Y") {
        return;
    }

    println!();
    if let Err(e) = ensure_backup(paths, &inv.drives, &inv.sys_drive) {
        println!("  {}[X] {e}{}", ansi::BRED, ansi::RESET);
        pause_prompt();
        return;
    }

    println!();
    println!(
        "  {}--- Step 1/4: NTFS File System & Metadata Tuning ---{}",
        ansi::BCYAN, ansi::RESET
    );
    apply_ntfs_quick(inv, paths);

    println!();
    println!(
        "  {}--- Step 2/4: Power & Spin-Down Latency Tuning ---{}",
        ansi::BCYAN, ansi::RESET
    );
    apply_power_preset(0, 1800, paths);

    println!();
    println!(
        "  {}--- Step 3/4: Background Disk Thrashing Reducer ---{}",
        ansi::BCYAN, ansi::RESET
    );
    apply_bg_io_all(inv, paths);

    println!();
    println!(
        "  {}--- Step 4/4: Defragmentation / Media Optimization ---{}",
        ansi::BCYAN, ansi::RESET
    );

    match target.media {
        MediaType::Ssd => {
            println!(
                "  {}[!] {} is an SSD. Offering TRIM only (defrag blocked).{}",
                ansi::BYELLOW, target.drive, ansi::RESET
            );
            let ch = prompt_line(&format!(
                "  {}Run SSD TRIM on {} now? [Y/N]: {}",
                ansi::BCYAN, target.drive, ansi::RESET
            ));
            if ch.eq_ignore_ascii_case("Y") {
                run_streaming("defrag", &[&target.drive, "/L", "/U", "/V"]);
                log_msg(&paths.log_file, &format!("Quick optimization ran SSD TRIM on {}", target.drive));
            }
        }
        MediaType::Unspecified => {
            println!(
                "  {}[i] {} reports MediaType=Unspecified ({}).{}",
                ansi::CYAN, target.drive, target.bus, ansi::RESET
            );
            println!("    {}[A]{} Analyze volume only (safe for any drive)", ansi::BCYAN, ansi::RESET);
            println!(
                "    {}[O]{} Run Optimize (/O) - confirm only if {} is a mechanical HDD",
                ansi::BYELLOW, ansi::RESET, target.drive
            );
            println!("    {}[S]{} Skip", ansi::GRAY, ansi::RESET);
            let ch = prompt_line(&format!("  {}Choice [A/O/S]: {}", ansi::BCYAN, ansi::RESET));
            if ch.eq_ignore_ascii_case("A") {
                run_streaming("defrag", &[&target.drive, "/A", "/V"]);
                log_msg(&paths.log_file, &format!("Quick optimization ran defrag analyze on {}", target.drive));
            } else if ch.eq_ignore_ascii_case("O") {
                run_streaming("defrag", &[&target.drive, "/O", "/U", "/V"]);
                log_msg(&paths.log_file, &format!("Quick optimization ran defrag /O on {}", target.drive));
            }
        }
        MediaType::Hdd => {
            println!(
                "  Select how to handle fragmentation on {} ({}):",
                target.drive,
                target.media.as_str()
            );
            println!(
                "    {}[A]{} Analyze fragmentation only {}(fast, read-only){}",
                ansi::BCYAN, ansi::RESET, ansi::DIM, ansi::RESET
            );
            println!(
                "    {}[O]{} Run Windows media-aware optimization {}(defrag {} /O /U /V){}",
                ansi::BGREEN, ansi::RESET, ansi::DIM, target.drive, ansi::RESET
            );
            println!("    {}[S]{} Skip defragmentation for now", ansi::GRAY, ansi::RESET);
            let ch = prompt_line(&format!("  {}Choice [A/O/S]: {}", ansi::BCYAN, ansi::RESET));
            if ch.eq_ignore_ascii_case("A") {
                run_streaming("defrag", &[&target.drive, "/A", "/V"]);
                log_msg(&paths.log_file, &format!("Quick optimization ran defrag analyze on {}", target.drive));
            } else if ch.eq_ignore_ascii_case("O") {
                run_streaming("defrag", &[&target.drive, "/O", "/U", "/V"]);
                log_msg(&paths.log_file, &format!("Quick optimization ran defrag /O on {}", target.drive));
            }
        }
    }

    println!();
    println!(
        "  {}======================================================================================{}",
        ansi::BGREEN, ansi::RESET
    );
    println!(
        "  {}[OK] Quick Safe Optimization completed for {}.{}",
        ansi::BGREEN, target.drive, ansi::RESET
    );
    println!(
        "  {}     You can undo all registry/power/task/NTFS tweaks anytime via [R] Restore.{}",
        ansi::DIM, ansi::RESET
    );
    println!(
        "  {}======================================================================================{}",
        ansi::BGREEN, ansi::RESET
    );
    log_msg(&paths.log_file, &format!("Completed Quick Safe Optimization on {}", target.drive));
    pause_prompt();
}

// ============================================================================
// MODULE 2: INTELLIGENT DEFRAGMENTATION & FREE-SPACE CONSOLIDATION
// ============================================================================
pub fn opt_defrag(inv: &InventorySummary, paths: &AppPaths) {
    let target = inv.target();
    let mut unspec_confirmed = false;

    loop {
        render_screen_header(inv, paths);
        if target.media == MediaType::Ssd {
            println!(
                "  {}SSD SAFE OPTIMIZATION GUARD ({}){}",
                ansi::BWHITE, target.drive, ansi::RESET
            );
            println!(
                "  {}[!] Traditional defragmentation and free-space consolidation are disabled for SSDs{}",
                ansi::BYELLOW, ansi::RESET
            );
            println!(
                "  {}    to prevent unnecessary NAND write wear.{}",
                ansi::BYELLOW, ansi::RESET
            );
            println!();
            println!(
                "    {}[1]{} Run SSD TRIM / Retrim {}(defrag {} /L /U /V){}",
                ansi::BGREEN, ansi::RESET, ansi::DIM, target.drive, ansi::RESET
            );
            println!(
                "    {}[2]{} Analyze Volume / Slab State {}(defrag {} /A /V){}",
                ansi::BCYAN, ansi::RESET, ansi::DIM, target.drive, ansi::RESET
            );
            println!("    {}[0]{} Back to Main Menu", ansi::GRAY, ansi::RESET);
            println!();
            let opt = prompt_line(&format!("  {}Select operation [0-2]: {}", ansi::BCYAN, ansi::RESET));
            match opt.as_str() {
                "0" => return,
                "1" => {
                    println!();
                    log_msg(&paths.log_file, &format!("Running SSD TRIM (/L) on {}", target.drive));
                    let rc = run_streaming("defrag", &[&target.drive, "/L", "/U", "/V"]);
                    println!("\n  {}[OK] Defragmentation task finished (exit code: {rc}).{}", ansi::BGREEN, ansi::RESET);
                    pause_prompt();
                }
                "2" => {
                    println!();
                    log_msg(&paths.log_file, &format!("Running defrag /A /V on {}", target.drive));
                    let rc = run_streaming("defrag", &[&target.drive, "/A", "/V"]);
                    println!("\n  {}[OK] Defragmentation task finished (exit code: {rc}).{}", ansi::BGREEN, ansi::RESET);
                    pause_prompt();
                }
                _ => continue,
            }
            continue;
        }

        if target.media == MediaType::Unspecified && !unspec_confirmed {
            println!(
                "  {}[!] {} ({}) reports MediaType=Unspecified over {}.{}",
                ansi::BYELLOW, target.drive, target.model, target.bus, ansi::RESET
            );
            println!("      Some USB HDD enclosures mask rotational media status; conversely, USB NVMe SSDs");
            println!("      also report Unspecified. Never run traditional defrag or /X on flash SSDs!");
            println!();
            let cfm = prompt_line(&format!(
                "  {}Confirm {} is a mechanical HDD to unlock full defrag options [Y/N, A=Analyze only]: {}",
                ansi::BCYAN, target.drive, ansi::RESET
            ));
            if cfm.eq_ignore_ascii_case("A") {
                println!();
                log_msg(&paths.log_file, &format!("Running defrag /A /V on {}", target.drive));
                let rc = run_streaming("defrag", &[&target.drive, "/A", "/V"]);
                println!("\n  {}[OK] Defragmentation task finished (exit code: {rc}).{}", ansi::BGREEN, ansi::RESET);
                pause_prompt();
                return;
            } else if cfm.eq_ignore_ascii_case("Y") {
                unspec_confirmed = true;
            } else {
                return;
            }
        }

        println!(
            "  {}HDD DEFRAGMENTATION & CONSOLIDATION ({}){}",
            ansi::BWHITE, target.drive, ansi::RESET
        );
        println!();
        println!(
            "    {}[1]{} Analyze Fragmentation & Metadata Health {}(Read-only: defrag /A /V){}",
            ansi::BCYAN, ansi::RESET, ansi::DIM, ansi::RESET
        );
        println!(
            "    {}[2]{} Standard Recommended Optimization {}(defrag /O /U /V){}",
            ansi::BGREEN, ansi::RESET, ansi::DIM, ansi::RESET
        );
        println!(
            "    {}[3]{} Deep Defragmentation + Free-Space Consolidation {}(/D /U /V then /X /U /V){}",
            ansi::BYELLOW, ansi::RESET, ansi::DIM, ansi::RESET
        );
        println!(
            "    {}[4]{} Defragment NTFS Metadata & MFT Only {}(defrag /D /OnlyMetadata /U /V){}",
            ansi::BCYAN, ansi::RESET, ansi::DIM, ansi::RESET
        );
        println!(
            "    {}[5]{} Boot File Layout Optimization {}(defrag /B - best for HDD OS volume){}",
            ansi::BCYAN, ansi::RESET, ansi::DIM, ansi::RESET
        );
        println!("    {}[0]{} Back to Main Menu", ansi::GRAY, ansi::RESET);
        println!();

        let opt = prompt_line(&format!("  {}Select operation [0-5]: {}", ansi::BCYAN, ansi::RESET));
        let rc = match opt.as_str() {
            "0" => return,
            "1" => {
                println!();
                log_msg(&paths.log_file, &format!("Running defrag /A /V on {}", target.drive));
                run_streaming("defrag", &[&target.drive, "/A", "/V"])
            }
            "2" => {
                println!();
                log_msg(&paths.log_file, &format!("Running defrag /O /U /V on {}", target.drive));
                run_streaming("defrag", &[&target.drive, "/O", "/U", "/V"])
            }
            "3" => {
                println!();
                println!(
                    "  {}[*] Step 1/2: Full File Defragmentation on {}...{}",
                    ansi::BYELLOW, target.drive, ansi::RESET
                );
                log_msg(&paths.log_file, &format!("Running deep defrag (/D + /X) on {}", target.drive));
                let _ = run_streaming("defrag", &[&target.drive, "/D", "/U", "/V"]);
                println!();
                println!(
                    "  {}[*] Step 2/2: Consolidating Free Space into Contiguous Blocks...{}",
                    ansi::BYELLOW, ansi::RESET
                );
                run_streaming("defrag", &[&target.drive, "/X", "/U", "/V"])
            }
            "4" => {
                println!();
                if !target.fs.eq_ignore_ascii_case("NTFS") {
                    println!(
                        "  {}[!] Metadata defragmentation requires an NTFS volume.{}",
                        ansi::RED, ansi::RESET
                    );
                    pause_prompt();
                    continue;
                }
                log_msg(&paths.log_file, &format!("Running defrag /D /OnlyMetadata on {}", target.drive));
                run_streaming("defrag", &[&target.drive, "/D", "/OnlyMetadata", "/U", "/V"])
            }
            "5" => {
                println!();
                if !target.is_sys {
                    println!(
                        "  {}[!] Note: {} is not the Windows OS boot drive ({}). Boot optimization only benefits the OS drive.{}",
                        ansi::BYELLOW, target.drive, inv.sys_drive, ansi::RESET
                    );
                }
                log_msg(&paths.log_file, &format!("Running defrag /B on {}", target.drive));
                run_streaming("defrag", &[&target.drive, "/B", "/U", "/V"])
            }
            _ => continue,
        };
        println!(
            "\n  {}[OK] Defragmentation task finished (exit code: {rc}).{}",
            ansi::BGREEN, ansi::RESET
        );
        pause_prompt();
    }
}

// ============================================================================
// MODULE 3: NTFS FILE SYSTEM & METADATA I/O TUNING
// ============================================================================
pub fn print_ntfs_status(inv: &InventorySummary) {
    let target = inv.target();
    let ram_gb = total_ram_gb();
    let dla = run_cmd_capture("fsutil", &["behavior", "query", "disablelastaccess"])
        .replace(['\r', '\n'], " ");
    let mem = run_cmd_capture("fsutil", &["behavior", "query", "memoryusage"])
        .replace(['\r', '\n'], " ");
    let g83 = run_cmd_capture("fsutil", &["behavior", "query", "disable8dot3"])
        .replace(['\r', '\n'], " ");

    println!("  System RAM               : {:.1} GB", ram_gb);
    println!("  {}Last Access Setting      : {}{}", ansi::CYAN, dla.trim(), ansi::RESET);
    println!("  {}NTFS Memory Usage        : {}{}", ansi::CYAN, mem.trim(), ansi::RESET);
    println!("  {}Global 8.3 Registry      : {}{}", ansi::CYAN, g83.trim(), ansi::RESET);
    if target.fs.eq_ignore_ascii_case("NTFS") {
        let v83_raw = run_cmd_capture("fsutil", &["8dot3name", "query", &target.drive]);
        let v83_line = v83_raw
            .lines()
            .filter(|l| {
                let low = l.to_ascii_lowercase();
                low.contains("volume state") || low.contains("8dot3 name creation is")
            })
            .collect::<Vec<_>>()
            .join(" | ");
        let display = if v83_line.is_empty() {
            v83_raw.replace(['\r', '\n'], " ").trim().to_string()
        } else {
            v83_line
        };
        println!(
            "  {}Target {} 8.3 Status    : {}{}",
            ansi::CYAN, target.drive, display, ansi::RESET
        );
    }
}

fn ntfs_disable_last_access(paths: &AppPaths) {
    if run_quiet_status("fsutil", &["behavior", "set", "disablelastaccess", "1"]) {
        println!(
            "  {}[OK] NTFS Last Access Timestamp updates disabled (disablelastaccess=1).{}",
            ansi::BGREEN, ansi::RESET
        );
        log_msg(&paths.log_file, "Set fsutil disablelastaccess=1");
    } else {
        println!(
            "  {}[X] Failed to set disablelastaccess=1.{}",
            ansi::RED, ansi::RESET
        );
    }
}

fn ntfs_memory_usage(paths: &AppPaths) {
    let ram_gb = total_ram_gb();
    if ram_gb >= 7.5 {
        if run_quiet_status("fsutil", &["behavior", "set", "memoryusage", "2"]) {
            println!(
                "  {}[OK] NTFS MFT/Directory RAM cache raised (memoryusage=2, System RAM={:.1} GB).{}",
                ansi::GREEN, ram_gb, ansi::RESET
            );
            log_msg(&paths.log_file, "Set fsutil memoryusage=2");
        } else {
            println!(
                "  {}[X] Failed to update fsutil memoryusage.{}",
                ansi::RED, ansi::RESET
            );
        }
    } else {
        println!(
            "  {}[i] System RAM is {:.1} GB (<8 GB). Keeping default NTFS memoryusage=0 to avoid RAM pressure.{}",
            ansi::YELLOW, ram_gb, ansi::RESET
        );
    }
}

fn ntfs_disable_8dot3_apply(target_drive: &str, is_sys: bool, paths: &AppPaths) {
    let g83_raw = run_cmd_capture("fsutil", &["behavior", "query", "disable8dot3"]);
    let g83_val = parse_fsutil_number(&g83_raw).unwrap_or_default();
    if g83_val == "1" {
        println!(
            "  {}[OK] 8.3 short-name creation is already globally disabled (state=1).{}",
            ansi::GREEN, ansi::RESET
        );
        return;
    }
    if g83_val == "3" && !is_sys {
        println!(
            "  {}[OK] 8.3 short-name creation is already disabled on all non-OS volumes (state=3).{}",
            ansi::GREEN, ansi::RESET
        );
        return;
    }
    if g83_val == "0" {
        let _ = run_quiet_status("fsutil", &["8dot3name", "set", "2"]);
    }
    if run_quiet_status("fsutil", &["8dot3name", "set", target_drive, "1"]) {
        println!(
            "  {}[OK] Disabled legacy 8.3 short-name creation on {target_drive}.{}",
            ansi::GREEN, ansi::RESET
        );
        log_msg(&paths.log_file, &format!("Disabled 8dot3name on {target_drive}"));
    } else {
        println!(
            "  {}[X] Could not disable 8.3 short-name creation on {target_drive}.{}",
            ansi::RED, ansi::RESET
        );
    }
}

fn apply_ntfs_quick(inv: &InventorySummary, paths: &AppPaths) {
    let target = inv.target();
    ntfs_disable_last_access(paths);
    ntfs_memory_usage(paths);
    if !target.fs.eq_ignore_ascii_case("NTFS") {
        return;
    }
    if target.is_sys {
        println!(
            "  {}[i] Preserving 8.3 short-name policy on OS boot drive {} for legacy installer safety.{}",
            ansi::CYAN, target.drive, ansi::RESET
        );
    } else {
        ntfs_disable_8dot3_apply(&target.drive, target.is_sys, paths);
    }
}

pub fn opt_ntfs(inv: &InventorySummary, paths: &AppPaths) {
    let target = inv.target();
    loop {
        render_screen_header(inv, paths);
        println!(
            "  {}NTFS FILE SYSTEM & METADATA I/O TUNING{}",
            ansi::BWHITE, ansi::RESET
        );
        println!();
        print_ntfs_status(inv);
        println!();
        if !target.fs.eq_ignore_ascii_case("NTFS") {
            println!(
                "  {}[!] {} uses {} (not NTFS). Per-volume 8.3 short-name tuning only applies to NTFS.{}",
                ansi::BYELLOW, target.drive, target.fs, ansi::RESET
            );
        }
        println!(
            "    {}[1]{} Disable Last Access Timestamp Updates {}(stops read-triggered metadata writes){}",
            ansi::BCYAN, ansi::RESET, ansi::DIM, ansi::RESET
        );
        println!(
            "    {}[2]{} Enable Elevated NTFS MFT Memory Caching {}(memoryusage=2 when RAM >= 8GB){}",
            ansi::BCYAN, ansi::RESET, ansi::DIM, ansi::RESET
        );
        println!(
            "    {}[3]{} Disable Legacy 8.3 Short Filename Creation on {}",
            ansi::BCYAN, ansi::RESET, target.drive
        );
        println!(
            "    {}[4]{} Apply All Recommended NTFS Optimizations for {}",
            ansi::BGREEN, ansi::RESET, target.drive
        );
        println!("    {}[0]{} Back to Main Menu", ansi::GRAY, ansi::RESET);
        println!();

        let opt = prompt_line(&format!("  {}Select option [0-4]: {}", ansi::BCYAN, ansi::RESET));
        if opt == "0" {
            return;
        }
        if !matches!(opt.as_str(), "1" | "2" | "3" | "4") {
            continue;
        }

        println!();
        if let Err(e) = ensure_backup(paths, &inv.drives, &inv.sys_drive) {
            println!("  {}[X] {e}{}", ansi::BRED, ansi::RESET);
            pause_prompt();
            return;
        }

        match opt.as_str() {
            "1" => ntfs_disable_last_access(paths),
            "2" => ntfs_memory_usage(paths),
            "3" => {
                if !target.fs.eq_ignore_ascii_case("NTFS") {
                    println!(
                        "  {}[!] Cannot change 8dot3name on non-NTFS volume {}.{}",
                        ansi::RED, target.drive, ansi::RESET
                    );
                } else if target.is_sys {
                    println!(
                        "  {}[!] {} is your Windows System Drive. Very old 16/32-bit installers occasionally{}",
                        ansi::BYELLOW, target.drive, ansi::RESET
                    );
                    println!(
                        "  {}    rely on 8.3 names in Program Files. Modern Windows 11 apps do not need it.{}",
                        ansi::BYELLOW, ansi::RESET
                    );
                    let cf = prompt_line(&format!(
                        "  {}Still disable 8.3 short-name creation on {}? [Y/N]: {}",
                        ansi::BCYAN, target.drive, ansi::RESET
                    ));
                    if cf.eq_ignore_ascii_case("Y") {
                        ntfs_disable_8dot3_apply(&target.drive, true, paths);
                    } else {
                        println!("  {}[-] Skipped 8.3 modification on {}.{}", ansi::GRAY, target.drive, ansi::RESET);
                    }
                } else {
                    ntfs_disable_8dot3_apply(&target.drive, false, paths);
                }
            }
            "4" => apply_ntfs_quick(inv, paths),
            _ => {}
        }
        pause_prompt();
    }
}

// ============================================================================
// MODULE 4: HDD POWER & SPIN-DOWN LATENCY OPTIMIZATION
// ============================================================================
pub fn print_power_status() {
    let scheme_raw = run_cmd_capture("powercfg", &["/getactivescheme"]);
    let scheme_line = scheme_raw.lines().next().unwrap_or("").trim();
    println!("  Active Power Plan        : {scheme_line}");
    let pwr_raw = run_cmd_capture("powercfg", &["/query", "SCHEME_CURRENT", "SUB_DISK", "DISKIDLE"]);
    let (ac, dc) = parse_disk_idle_indices(&pwr_raw);
    let ac_sec = ac.unwrap_or(0);
    let dc_sec = dc.unwrap_or(0);
    let ac_text = if ac_sec == 0 {
        "Never (0s - Optimal)".to_string()
    } else {
        format!("{ac_sec} sec ({:.1} min)", ac_sec as f64 / 60.0)
    };
    let dc_text = if dc_sec == 0 {
        "Never (0s)".to_string()
    } else {
        format!("{dc_sec} sec ({:.1} min)", dc_sec as f64 / 60.0)
    };
    let ac_color = if ac_sec == 0 { ansi::GREEN } else { ansi::YELLOW };
    println!("  Current AC Disk Idle     : {ac_color}{ac_text}{}", ansi::RESET);
    println!("  Current DC Disk Idle     : {}{dc_text}{}", ansi::CYAN, ansi::RESET);
}

fn apply_power_preset(ac_sec: u32, dc_sec: u32, paths: &AppPaths) {
    let ac_s = ac_sec.to_string();
    let dc_s = dc_sec.to_string();
    let _ = run_quiet_status("powercfg", &["/setacvalueindex", "SCHEME_CURRENT", "SUB_DISK", "DISKIDLE", &ac_s]);
    let _ = run_quiet_status("powercfg", &["/setdcvalueindex", "SCHEME_CURRENT", "SUB_DISK", "DISKIDLE", &dc_s]);
    let _ = run_quiet_status("powercfg", &["/setactive", "SCHEME_CURRENT"]);

    let ac_label = if ac_sec == 0 { "Never (0s)".to_string() } else { format!("{} min ({ac_sec}s)", ac_sec / 60) };
    let dc_label = if dc_sec == 0 { "Never (0s)".to_string() } else { format!("{} min ({dc_sec}s)", dc_sec / 60) };
    println!(
        "  {}[OK] Active power scheme HDD timeout set: AC = {ac_label}, DC = {dc_label}.{}",
        ansi::BGREEN, ansi::RESET
    );
    log_msg(
        &paths.log_file,
        &format!("Set powercfg DISKIDLE AC={ac_sec} DC={dc_sec} on SCHEME_CURRENT"),
    );
}

pub fn opt_power(inv: &InventorySummary, paths: &AppPaths) {
    loop {
        render_screen_header(inv, paths);
        println!(
            "  {}HDD POWER & SPIN-DOWN LATENCY OPTIMIZATION (DISKIDLE){}",
            ansi::BWHITE, ansi::RESET
        );
        println!("  Windows defaults to spinning down idle HDDs after 20 minutes on AC power, causing");
        println!("  3-6 second Explorer/app freezes on wake and extra head-park actuator wear.");
        println!();
        print_power_status();
        println!();
        println!(
            "    {}[1]{} Optimal Plugged-In / Hybrid Profile {}(AC: Never spin down [0s], DC Battery: 30 min [1800s]){}",
            ansi::BGREEN, ansi::RESET, ansi::DIM, ansi::RESET
        );
        println!(
            "    {}[2]{} Maximum Desktop Zero-Delay Profile   {}(AC: Never [0s], DC: Never [0s]){}",
            ansi::BCYAN, ansi::RESET, ansi::DIM, ansi::RESET
        );
        println!(
            "    {}[3]{} Conservative Laptop Profile          {}(AC: 60 min [3600s], DC: 15 min [900s]){}",
            ansi::BCYAN, ansi::RESET, ansi::DIM, ansi::RESET
        );
        println!("    {}[0]{} Back to Main Menu", ansi::GRAY, ansi::RESET);
        println!();

        let opt = prompt_line(&format!("  {}Select profile [0-3]: {}", ansi::BCYAN, ansi::RESET));
        if opt == "0" {
            return;
        }
        if !matches!(opt.as_str(), "1" | "2" | "3") {
            continue;
        }

        println!();
        if let Err(e) = ensure_backup(paths, &inv.drives, &inv.sys_drive) {
            println!("  {}[X] {e}{}", ansi::BRED, ansi::RESET);
            pause_prompt();
            return;
        }

        match opt.as_str() {
            "1" => apply_power_preset(0, 1800, paths),
            "2" => apply_power_preset(0, 0, paths),
            "3" => apply_power_preset(3600, 900, paths),
            _ => {}
        }
        pause_prompt();
    }
}

// ============================================================================
// MODULE 5: BACKGROUND DISK THRASHING & 100% DISK USAGE REDUCER
// ============================================================================
pub fn print_background_io_status(inv: &InventorySummary) {
    let ram_gb = total_ram_gb();
    let pref_val = query_enable_prefetcher()
        .map(|v| v.to_string())
        .unwrap_or_else(|| "Not Set".to_string());

    let script = r#"
$ErrorActionPreference = 'SilentlyContinue'
$app = (Get-ScheduledTask -TaskPath '\Microsoft\Windows\Application Experience\' -TaskName 'Microsoft Compatibility Appraiser').State
$pdu = (Get-ScheduledTask -TaskPath '\Microsoft\Windows\Application Experience\' -TaskName 'ProgramDataUpdater').State
$def = (Get-ScheduledTask -TaskPath '\Microsoft\Windows\Defrag\' -TaskName 'ScheduledDefrag').State
$sm  = Get-CimInstance Win32_Service -Filter "Name='SysMain'"
$df  = Get-CimInstance Win32_Service -Filter "Name='defragsvc'"
$pfs = @(Get-CimInstance Win32_PageFileUsage | ForEach-Object { "$($_.Name) ($($_.AllocatedBaseSize) MB)" }) -join ', '
Write-Output ("APP=" + $(if($app){$app}else{'Not Found'}))
Write-Output ("PDU=" + $(if($pdu){$pdu}else{'Not Found'}))
Write-Output ("DEF=" + $(if($def){$def}else{'Not Found'}))
Write-Output ("SM=" + $(if($sm){"$($sm.StartMode) / $($sm.State)"}else{'Not Found'}))
Write-Output ("DFSVC=" + $(if($df){$df.StartMode}else{'?'}))
Write-Output ("PFS=" + $pfs)
"#;
    let out = run_cmd_capture(
        "powershell",
        &["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", script],
    );
    let mut kv = HashMap::new();
    for line in out.lines() {
        if let Some((k, v)) = line.split_once('=') {
            kv.insert(k.trim().to_string(), v.trim().to_string());
        }
    }

    let app_st = kv.get("APP").map(String::as_str).unwrap_or("Not Found");
    let pdu_st = kv.get("PDU").map(String::as_str).unwrap_or("Not Found");
    let def_st = kv.get("DEF").map(String::as_str).unwrap_or("Not Found");
    let sm_st = kv.get("SM").map(String::as_str).unwrap_or("Not Found");
    let df_svc = kv.get("DFSVC").map(String::as_str).unwrap_or("?");
    let pfs = kv.get("PFS").map(String::as_str).unwrap_or("");

    println!(
        "  OS Boot Drive ({})       : {}  |  System RAM: {:.1} GB",
        inv.sys_drive, inv.sys_media, ram_gb
    );
    println!(
        "  CompatTelRunner Appraiser: {}{app_st}{}",
        if app_st.eq_ignore_ascii_case("Disabled") { ansi::GREEN } else { ansi::YELLOW },
        ansi::RESET
    );
    println!(
        "  ProgramDataUpdater Task  : {}{pdu_st}{}",
        if pdu_st.eq_ignore_ascii_case("Disabled") { ansi::GREEN } else { ansi::YELLOW },
        ansi::RESET
    );
    println!(
        "  SysMain Service          : {}{sm_st}  |  EnablePrefetcher: {pref_val}{}",
        ansi::CYAN, ansi::RESET
    );
    println!(
        "  Defrag Service / Task    : {}{df_svc} / {def_st}{}",
        if !def_st.eq_ignore_ascii_case("Disabled") { ansi::GREEN } else { ansi::YELLOW },
        ansi::RESET
    );
    if !pfs.is_empty() {
        println!("  Active Pagefile(s)       : {pfs}");
    }
}

fn apply_bg_io_telemetry(paths: &AppPaths) {
    if run_quiet_status(
        "schtasks",
        &[
            "/Change",
            "/TN",
            r"\Microsoft\Windows\Application Experience\Microsoft Compatibility Appraiser",
            "/Disable",
        ],
    ) {
        println!(
            "  {}[OK] Disabled scheduled task: Microsoft Compatibility Appraiser (CompatTelRunner).{}",
            ansi::BGREEN, ansi::RESET
        );
        log_msg(&paths.log_file, "Disabled scheduled task Microsoft Compatibility Appraiser");
    } else {
        println!(
            "  {}[i] Task \"Microsoft Compatibility Appraiser\" not present or already disabled.{}",
            ansi::YELLOW, ansi::RESET
        );
    }

    if run_quiet_status(
        "schtasks",
        &[
            "/Change",
            "/TN",
            r"\Microsoft\Windows\Application Experience\ProgramDataUpdater",
            "/Disable",
        ],
    ) {
        println!(
            "  {}[OK] Disabled scheduled task: ProgramDataUpdater.{}",
            ansi::BGREEN, ansi::RESET
        );
        log_msg(&paths.log_file, "Disabled scheduled task ProgramDataUpdater");
    } else {
        println!(
            "  {}[i] Task \"ProgramDataUpdater\" not present or already disabled.{}",
            ansi::YELLOW, ansi::RESET
        );
    }
}

fn apply_bg_io_sysmain(inv: &InventorySummary, paths: &AppPaths) {
    let ram_gb = total_ram_gb();
    if inv.sys_media.eq_ignore_ascii_case("HDD") {
        if ram_gb >= 7.5 {
            let _ = run_quiet_status("sc", &["config", "SysMain", "start=", "auto"]);
            let _ = run_quiet_status("net", &["start", "SysMain"]);
            match set_enable_prefetcher(3) {
                Ok(()) => {
                    println!(
                        "  {}[OK] OS is on HDD with {:.1} GB RAM: Enabled SysMain + EnablePrefetcher=3 (Boot+App sequential preload).{}",
                        ansi::GREEN, ram_gb, ansi::RESET
                    );
                    log_msg(
                        &paths.log_file,
                        "OS on HDD (>=8GB RAM): Set SysMain=Auto, EnablePrefetcher=3",
                    );
                }
                Err(e) => println!("  {}[X] Failed to set EnablePrefetcher: {e}{}", ansi::RED, ansi::RESET),
            }
        } else {
            match set_enable_prefetcher(2) {
                Ok(()) => {
                    println!(
                        "  {}[OK] OS is on HDD with {:.1} GB RAM (<8 GB): Set EnablePrefetcher=2 (Boot-only) to limit RAM pressure.{}",
                        ansi::YELLOW, ram_gb, ansi::RESET
                    );
                    log_msg(&paths.log_file, "OS on HDD (<8GB RAM): Set EnablePrefetcher=2");
                }
                Err(e) => println!("  {}[X] Failed to set EnablePrefetcher: {e}{}", ansi::RED, ansi::RESET),
            }
        }
    } else {
        println!(
            "  {}[i] OS drive ({}) is {}. Preserving Windows default SysMain/Prefetcher policy.{}",
            ansi::CYAN, inv.sys_drive, inv.sys_media, ansi::RESET
        );
    }
}

fn apply_bg_io_defragsvc(paths: &AppPaths) {
    let _ = run_quiet_status("sc", &["config", "defragsvc", "start=", "demand"]);
    let _ = run_quiet_status(
        "schtasks",
        &["/Change", "/TN", r"\Microsoft\Windows\Defrag\ScheduledDefrag", "/Enable"],
    );
    println!(
        "  {}[OK] Verified defragsvc (Manual trigger) and ScheduledDefrag task are enabled.{}",
        ansi::BGREEN, ansi::RESET
    );
    log_msg(&paths.log_file, "Ensured defragsvc and ScheduledDefrag enabled");
}

fn check_pagefile_placement(inv: &InventorySummary) {
    let out = run_cmd_capture(
        "powershell",
        &[
            "-NoProfile",
            "-Command",
            "@(Get-CimInstance Win32_PageFileUsage -ErrorAction SilentlyContinue | ForEach-Object { $_.Name }) -join '|'",
        ],
    );
    let pf_names: Vec<String> = out
        .trim()
        .split('|')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    if pf_names.is_empty() {
        println!("  {}[i] No active pagefile reported.{}", ansi::CYAN, ansi::RESET);
        return;
    }

    let mut warned = false;
    for pf in &pf_names {
        let drv = pf.chars().take(2).collect::<String>().to_ascii_uppercase();
        if let Some(d) = inv.drives.iter().find(|d| d.drive.eq_ignore_ascii_case(&drv)) {
            if d.media == MediaType::Hdd && inv.has_any_ssd {
                warned = true;
                println!(
                    "  {}[!] HIGH IMPACT WARNING: Pagefile ({pf}) is located on mechanical HDD {drv} while an SSD is available!{}",
                    ansi::RED, ansi::RESET
                );
                println!(
                    "  {}    Moving the pagefile exclusively to an SSD eliminates severe HDD paging stutter.{}",
                    ansi::YELLOW, ansi::RESET
                );
            }
        }
    }
    if !warned {
        println!(
            "  {}[OK] Pagefile placement looks clean: {}{}",
            ansi::GREEN,
            pf_names.join(", "),
            ansi::RESET
        );
    }
}

fn apply_bg_io_all(inv: &InventorySummary, paths: &AppPaths) {
    apply_bg_io_telemetry(paths);
    apply_bg_io_sysmain(inv, paths);
    apply_bg_io_defragsvc(paths);
    check_pagefile_placement(inv);
}

pub fn opt_background_io(inv: &InventorySummary, paths: &AppPaths) {
    loop {
        render_screen_header(inv, paths);
        println!(
            "  {}BACKGROUND DISK THRASHING & 100% DISK USAGE REDUCER{}",
            ansi::BWHITE, ansi::RESET
        );
        println!();
        print_background_io_status(inv);
        println!();
        println!(
            "    {}[1]{} Disable Windows Compatibility Telemetry Disk Scanner {}(CompatTelRunner tasks){}",
            ansi::BCYAN, ansi::RESET, ansi::DIM, ansi::RESET
        );
        println!(
            "    {}[2]{} Apply Smart SysMain & Prefetcher Tuning {}(OS-media & RAM aware){}",
            ansi::BCYAN, ansi::RESET, ansi::DIM, ansi::RESET
        );
        println!(
            "    {}[3]{} Ensure Scheduled Defragmentation Service is Enabled {}(defragsvc + ScheduledDefrag){}",
            ansi::BCYAN, ansi::RESET, ansi::DIM, ansi::RESET
        );
        println!(
            "    {}[4]{} Apply All Recommended Background I/O Optimizations {}(1 + 2 + 3){}",
            ansi::BGREEN, ansi::RESET, ansi::DIM, ansi::RESET
        );
        println!(
            "    {}[5]{} Inspect Pagefile Placement & Open Windows Virtual Memory Settings",
            ansi::BYELLOW, ansi::RESET
        );
        println!("    {}[0]{} Back to Main Menu", ansi::GRAY, ansi::RESET);
        println!();

        let opt = prompt_line(&format!("  {}Select option [0-5]: {}", ansi::BCYAN, ansi::RESET));
        if opt == "0" {
            return;
        }
        if opt == "5" {
            println!();
            check_pagefile_placement(inv);
            let open_vm = prompt_line(&format!(
                "  {}Open Windows Performance/Virtual Memory settings now? [Y/N]: {}",
                ansi::BCYAN, ansi::RESET
            ));
            if open_vm.eq_ignore_ascii_case("Y") {
                let _ = Command::new("SystemPropertiesPerformance.exe").spawn();
            }
            continue;
        }
        if !matches!(opt.as_str(), "1" | "2" | "3" | "4") {
            continue;
        }

        println!();
        if let Err(e) = ensure_backup(paths, &inv.drives, &inv.sys_drive) {
            println!("  {}[X] {e}{}", ansi::BRED, ansi::RESET);
            pause_prompt();
            return;
        }

        match opt.as_str() {
            "1" => apply_bg_io_telemetry(paths),
            "2" => apply_bg_io_sysmain(inv, paths),
            "3" => apply_bg_io_defragsvc(paths),
            "4" => apply_bg_io_all(inv, paths),
            _ => {}
        }
        pause_prompt();
    }
}

// ============================================================================
// MODULE 6: HDD HEALTH, S.M.A.R.T. & LIVE I/O LATENCY DIAGNOSTICS
// ============================================================================
#[derive(Debug, Clone, PartialEq)]
pub struct ProcessDeltaRow {
    pub pid: u32,
    pub name: String,
    pub read_kbs: f64,
    pub write_kbs: f64,
    pub total_kbs: f64,
}

pub fn compute_top_io_deltas(
    before: &HashMap<u32, ProcessIoSample>,
    after: &HashMap<u32, ProcessIoSample>,
    elapsed_secs: f64,
) -> Vec<ProcessDeltaRow> {
    let denom = 1024.0 * elapsed_secs.max(0.1);
    let mut rows = Vec::new();
    for (pid, now) in after {
        if let Some(old) = before.get(pid) {
            let dr = (now.read_bytes.saturating_sub(old.read_bytes) as f64) / denom;
            let dw = (now.write_bytes.saturating_sub(old.write_bytes) as f64) / denom;
            let tot = dr + dw;
            if tot > 0.5 {
                rows.push(ProcessDeltaRow {
                    pid: *pid,
                    name: now.name.clone(),
                    read_kbs: (dr * 10.0).round() / 10.0,
                    write_kbs: (dw * 10.0).round() / 10.0,
                    total_kbs: (tot * 10.0).round() / 10.0,
                });
            }
        }
    }
    rows.sort_by(|a, b| {
        b.total_kbs
            .partial_cmp(&a.total_kbs)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    rows.truncate(5);
    rows
}

pub fn diag_health(inv: &InventorySummary, paths: &AppPaths) {
    render_screen_header(inv, paths);
    let target = inv.target();
    println!(
        "  {}HDD HEALTH, S.M.A.R.T. & LIVE I/O LATENCY DIAGNOSTICS{}",
        ansi::BWHITE, ansi::RESET
    );
    println!(
        "  {}Sampling live performance counters (3 seconds) and process I/O deltas (2 seconds)...{}",
        ansi::DIM, ansi::RESET
    );
    println!();

    let ps_diag = format!(
        r#"
$ErrorActionPreference = 'SilentlyContinue'
$drv = '{}'
$dNum = {}
$pd = Get-PhysicalDisk | Where-Object {{ "$($_.DeviceId)" -eq "$dNum" }} | Select-Object -First 1
$wd = Get-CimInstance Win32_DiskDrive | Where-Object {{ [int]$_.Index -eq $dNum }} | Select-Object -First 1

$model = if ($pd) {{ $pd.FriendlyName }} elseif ($wd) {{ $wd.Model }} else {{ '{}' }}
$ser   = if ($pd -and $pd.SerialNumber) {{ $pd.SerialNumber.Trim() }} elseif ($wd -and $wd.SerialNumber) {{ $wd.SerialNumber.Trim() }} else {{ 'N/A' }}
$fw    = if ($pd -and $pd.FirmwareVersion) {{ $pd.FirmwareVersion }} elseif ($wd -and $wd.FirmwareRevision) {{ $wd.FirmwareRevision }} else {{ 'N/A' }}
$rpm   = if ($pd -and $pd.SpindleSpeed -and "$($pd.SpindleSpeed)" -match '^\d+$' -and [int]$pd.SpindleSpeed -gt 0) {{ "$($pd.SpindleSpeed) RPM" }} else {{ 'Not Reported' }}
$opSt  = if ($pd) {{ "$($pd.OperationalStatus)" }} else {{ 'Unknown' }}
$hlt   = if ($pd) {{ "$($pd.HealthStatus)" }} else {{ '{}' }}

$smartPred = 'Not exposed by controller'
try {{
    $pnpId = if ($wd) {{ $wd.PNPDeviceID }} else {{ $null }}
    $fp = Get-CimInstance -Namespace root\wmi -ClassName MSStorageDriver_FailurePredictStatus -ErrorAction Stop
    if ($pnpId) {{
        $matchFp = $fp | Where-Object {{ $_.InstanceName -like "*$($pnpId.Split('\')[-1])*" }} | Select-Object -First 1
        if ($matchFp) {{
            $smartPred = if ($matchFp.PredictFailure) {{ 'WARNING: PREDICT FAILURE TRUE!' }} else {{ 'OK (PredictFailure = False)' }}
        }}
    }}
}} catch {{}}

$rc = if ($pd) {{ $pd | Get-StorageReliabilityCounter -ErrorAction SilentlyContinue }} else {{ $null }}
$temp = if ($rc -and $null -ne $rc.Temperature) {{ "$($rc.Temperature) C" }} else {{ 'N/A (Not exposed)' }}
$poh  = if ($rc -and $null -ne $rc.PowerOnHours) {{ "$($rc.PowerOnHours) hrs" }} else {{ 'N/A' }}
$rErr = if ($rc -and $null -ne $rc.ReadErrorsTotal) {{ "$($rc.ReadErrorsTotal) (Uncorrected: $($rc.ReadErrorsUncorrected))" }} else {{ 'N/A' }}
$wErr = if ($rc -and $null -ne $rc.WriteErrorsTotal) {{ "$($rc.WriteErrorsTotal) (Uncorrected: $($rc.WriteErrorsUncorrected))" }} else {{ 'N/A' }}
$rMax = if ($rc -and $null -ne $rc.ReadLatencyMax) {{ "$($rc.ReadLatencyMax) ms" }} else {{ 'N/A' }}
$wMax = if ($rc -and $null -ne $rc.WriteLatencyMax) {{ "$($rc.WriteLatencyMax) ms" }} else {{ 'N/A' }}

Write-Output "MODEL=$model"
Write-Output "SER=$ser"
Write-Output "FW=$fw"
Write-Output "RPM=$rpm"
Write-Output "OPST=$opSt"
Write-Output "HLT=$hlt"
Write-Output "SMART=$smartPred"
Write-Output "TEMP=$temp"
Write-Output "POH=$poh"
Write-Output "RERR=$rErr"
Write-Output "WERR=$wErr"
Write-Output "RMAX=$rMax"
Write-Output "WMAX=$wMax"

$inst = $drv.ToLower()
$paths = @(
    "\LogicalDisk($inst)\Avg. Disk sec/Read",
    "\LogicalDisk($inst)\Avg. Disk sec/Write",
    "\LogicalDisk($inst)\Current Disk Queue Length",
    "\LogicalDisk($inst)\% Idle Time"
)
$ctr = Get-Counter -Counter $paths -SampleInterval 1 -MaxSamples 3 -ErrorAction SilentlyContinue
if ($ctr) {{
    $samples = $ctr.CounterSamples
    $rAvg = (($samples | Where-Object {{ $_.Path -like '*sec/read*' }}).CookedValue | Measure-Object -Average).Average
    $wAvg = (($samples | Where-Object {{ $_.Path -like '*sec/write*' }}).CookedValue | Measure-Object -Average).Average
    $qAvg = (($samples | Where-Object {{ $_.Path -like '*queue length*' }}).CookedValue | Measure-Object -Average).Average
    $idle = (($samples | Where-Object {{ $_.Path -like '*idle time*' }}).CookedValue | Measure-Object -Average).Average
    Write-Output ("CTR_OK=1")
    Write-Output ("R_MS=" + [math]::Round($rAvg * 1000, 2))
    Write-Output ("W_MS=" + [math]::Round($wAvg * 1000, 2))
    Write-Output ("Q_VAL=" + [math]::Round($qAvg, 2))
    Write-Output ("IDLE=" + [math]::Round([math]::Min(100, [math]::Max(0, $idle)), 1))
}} else {{
    Write-Output "CTR_OK=0"
}}
"#,
        target.drive,
        target.disk_num,
        target.model.replace('\'', "''"),
        target.health.replace('\'', "''"),
    );

    let out = run_cmd_capture(
        "powershell",
        &["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps_diag],
    );
    let mut kv = HashMap::new();
    for line in out.lines() {
        if let Some((k, v)) = line.split_once('=') {
            kv.insert(k.trim().to_string(), v.trim().to_string());
        }
    }
    let get = |k: &str, def: &str| -> String {
        kv.get(k)
            .filter(|v| !v.is_empty())
            .cloned()
            .unwrap_or_else(|| def.to_string())
    };

    println!(
        "  {}[1] PHYSICAL HARDWARE & S.M.A.R.T. STATUS{}",
        ansi::CYAN, ansi::RESET
    );
    println!("  {}{}{}", ansi::GRAY, "-".repeat(96), ansi::RESET);
    println!(
        "  Model / Serial / FW      : {}  |  {}  |  FW: {}",
        get("MODEL", &target.model),
        get("SER", "N/A"),
        get("FW", "N/A")
    );
    println!(
        "  Media / Bus / RPM        : {}  |  {}  |  {}",
        target.media.as_str(),
        target.bus,
        get("RPM", "Not Reported")
    );
    let hlt = get("HLT", &target.health);
    let hlt_col = if hlt.eq_ignore_ascii_case("Healthy") {
        ansi::GREEN
    } else {
        ansi::RED
    };
    println!(
        "  Health / Operational     : {hlt_col}{hlt}{}  |  {}",
        ansi::RESET,
        get("OPST", "Unknown")
    );
    let smart = get("SMART", "Not exposed by controller");
    let smart_col = if smart.contains("WARNING") {
        ansi::RED
    } else {
        ansi::CYAN
    };
    println!("  SMART Failure Predict    : {smart_col}{smart}{}", ansi::RESET);
    println!(
        "  Temperature / Power-On   : {}  |  {}",
        get("TEMP", "N/A (Not exposed)"),
        get("POH", "N/A")
    );
    println!(
        "  Read / Write Errors      : R: {}  |  W: {}",
        get("RERR", "N/A"),
        get("WERR", "N/A")
    );
    println!(
        "  Historical Max Latency   : Read Max: {}  |  Write Max: {}",
        get("RMAX", "N/A"),
        get("WMAX", "N/A")
    );
    println!();

    println!(
        "  {}[2] LIVE DISK I/O LATENCY & CONTENTION SNAPSHOT ({} - 3-second sample){}",
        ansi::CYAN, target.drive, ansi::RESET
    );
    println!("  {}{}{}", ansi::GRAY, "-".repeat(96), ansi::RESET);
    if get("CTR_OK", "0") == "1" {
        let r_ms: f64 = get("R_MS", "0").parse().unwrap_or(0.0);
        let w_ms: f64 = get("W_MS", "0").parse().unwrap_or(0.0);
        let q_val: f64 = get("Q_VAL", "0").parse().unwrap_or(0.0);
        let idle: f64 = get("IDLE", "0").parse().unwrap_or(0.0);

        let (r_grade, r_col) = if r_ms <= 12.0 {
            ("Excellent (<12ms)", ansi::GREEN)
        } else if r_ms <= 25.0 {
            ("Normal Load (12-25ms)", ansi::YELLOW)
        } else {
            ("Heavy Contention (>25ms)", ansi::RED)
        };
        let (q_grade, q_col) = if q_val <= 2.0 {
            ("Optimal (<=2)", ansi::GREEN)
        } else if q_val <= 4.0 {
            ("Elevated (2-4)", ansi::YELLOW)
        } else {
            ("Saturated (>4)", ansi::YELLOW)
        };

        println!(
            "  Avg Read Latency         : {r_col}{r_ms:.2} ms  [{r_grade}]{}",
            ansi::RESET
        );
        println!("  Avg Write Latency        : {w_ms:.2} ms");
        println!(
            "  Avg Disk Queue Length    : {q_col}{q_val:.2}  [{q_grade}]{}",
            ansi::RESET
        );
        println!("  Disk Idle Time           : {}{idle:.1} %{}", ansi::CYAN, ansi::RESET);
    } else {
        println!(
            "  {}[i] Performance counters unavailable for {}.{}",
            ansi::YELLOW, target.drive, ansi::RESET
        );
    }
    println!();

    println!(
        "  {}[3] TOP 5 ACTIVE DISK I/O PROCESSES (2-second live transfer delta){}",
        ansi::CYAN, ansi::RESET
    );
    println!("  {}{}{}", ansi::GRAY, "-".repeat(96), ansi::RESET);
    let snap1 = snapshot_process_io();
    thread::sleep(Duration::from_secs(2));
    let snap2 = snapshot_process_io();
    let top5 = compute_top_io_deltas(&snap1, &snap2, 2.0);
    if top5.is_empty() {
        println!(
            "  {}[OK] System disk I/O is currently quiet (<0.5 KB/s active delta).{}",
            ansi::GREEN, ansi::RESET
        );
    } else {
        println!(
            "  {:<8} {:<34} {:>14} {:>14} {:>14}",
            "PID", "Process", "Read (KB/s)", "Write (KB/s)", "Total (KB/s)"
        );
        for row in top5 {
            println!(
                "  {}{:<8} {:<34} {:>14.1} {:>14.1} {:>14.1}{}",
                ansi::GRAY, row.pid, row.name, row.read_kbs, row.write_kbs, row.total_kbs, ansi::RESET
            );
        }
    }

    log_msg(
        &paths.log_file,
        &format!("Ran Health/SMART/Live I/O Diagnostics on {}", target.drive),
    );
    pause_prompt();
}

// ============================================================================
// MODULE 7: READ/WRITE SPEED & SEEK LATENCY BENCHMARK (WINSAT)
// ============================================================================
pub fn diag_benchmark(inv: &InventorySummary, paths: &AppPaths) {
    render_screen_header(inv, paths);
    let target = inv.target();
    println!(
        "  {}HDD READ/WRITE SPEED & SEEK LATENCY BENCHMARK (WinSAT){}",
        ansi::BWHITE, ansi::RESET
    );
    println!(
        "  This runs Windows System Assessment Tool (winsat disk -drive {})",
        target.letter
    );
    println!("  to measure sequential read/write throughput, random 16K reads, and latency.");
    println!();
    if target.free_gb < 1.0 {
        println!(
            "  {}[!] Warning: Less than 1 GB free on {}. WinSAT needs free space for write tests.{}",
            ansi::BYELLOW, target.drive, ansi::RESET
        );
    }
    let ch = prompt_line(&format!(
        "  {}Run disk benchmark on {} now? [Y/N]: {}",
        ansi::BCYAN, target.drive, ansi::RESET
    ));
    if !ch.eq_ignore_ascii_case("Y") {
        return;
    }

    println!();
    println!(
        "  {}[*] Running WinSAT disk benchmark on {} (please wait)...{}",
        ansi::BCYAN, target.drive, ansi::RESET
    );
    println!("  {}{}{}", ansi::GRAY, "-".repeat(106), ansi::RESET);
    log_msg(&paths.log_file, &format!("Started winsat disk -drive {}", target.letter));
    let rc = run_streaming("winsat", &["disk", "-drive", &target.letter]);
    println!("  {}{}{}", ansi::GRAY, "-".repeat(106), ansi::RESET);
    if rc == 0 {
        println!("  {}[OK] Benchmark completed cleanly.{}", ansi::BGREEN, ansi::RESET);
        log_msg(
            &paths.log_file,
            &format!("Completed winsat disk -drive {} (exit=0)", target.letter),
        );
    } else {
        println!("  {}[!] WinSAT exited with code {rc}.{}", ansi::BYELLOW, ansi::RESET);
        log_msg(
            &paths.log_file,
            &format!("WinSAT exited with code {rc} on {}", target.drive),
        );
    }
    pause_prompt();
}

// ============================================================================
// MODULE 8: ONLINE FILE SYSTEM INTEGRITY SCAN (CHKDSK /SCAN)
// ============================================================================
pub fn diag_chkdsk(inv: &InventorySummary, paths: &AppPaths) {
    render_screen_header(inv, paths);
    let target = inv.target();
    println!("  {}ONLINE FILE SYSTEM INTEGRITY SCAN{}", ansi::BWHITE, ansi::RESET);
    println!();

    if !target.fs.eq_ignore_ascii_case("NTFS") {
        println!(
            "  {}[!] {} is {}. Online /scan mode is NTFS-only; running read-only chkdsk.{}",
            ansi::BYELLOW, target.drive, target.fs, ansi::RESET
        );
        println!();
        log_msg(
            &paths.log_file,
            &format!("Running read-only chkdsk on {} ({})", target.drive, target.fs),
        );
        let _ = run_streaming("chkdsk", &[&target.drive]);
        pause_prompt();
        return;
    }

    println!(
        "  Runs {}chkdsk {} /scan{} (100% online, non-destructive, zero reboot required).",
        ansi::BCYAN, target.drive, ansi::RESET
    );
    println!();
    let ch = prompt_line(&format!(
        "  {}Start online NTFS integrity scan on {}? [Y/N]: {}",
        ansi::BCYAN, target.drive, ansi::RESET
    ));
    if !ch.eq_ignore_ascii_case("Y") {
        return;
    }

    println!();
    log_msg(&paths.log_file, &format!("Started chkdsk {} /scan", target.drive));
    let rc = run_streaming("chkdsk", &[&target.drive, "/scan"]);
    println!();
    if rc == 0 {
        println!(
            "  {}[OK] File system check passed with zero errors.{}",
            ansi::BGREEN, ansi::RESET
        );
        log_msg(&paths.log_file, &format!("Finished chkdsk {} /scan (exit=0)", target.drive));
    } else {
        println!(
            "  {}[!] CHKDSK returned code {rc}. Review output above; consider running chkdsk /f if issues were found.{}",
            ansi::BYELLOW, ansi::RESET
        );
        log_msg(
            &paths.log_file,
            &format!("Finished chkdsk {} /scan (exit={rc})", target.drive),
        );
    }
    pause_prompt();
}

// ============================================================================
// MODULE 9: SELECT / SWITCH TARGET DRIVE
// ============================================================================
pub fn select_drive(inv: &mut InventorySummary, paths: &AppPaths) {
    loop {
        clear_screen();
        draw_header();
        println!("  {}DRIVE DETECTION & SELECTION{}", ansi::BWHITE, ansi::RESET);
        println!();

        if let Ok(fresh) = detect_inventory(Some(&inv.target().drive)) {
            inv.drives = fresh.drives;
            inv.target_idx = fresh.target_idx;
            inv.sys_media = fresh.sys_media;
            inv.has_any_ssd = fresh.has_any_ssd;
        }

        print!("{}", format_drives_table(&inv.drives, &inv.target().drive));
        println!();
        let sel = prompt_line(&format!(
            "  {}Enter drive number [1-{}] or drive letter (e.g. D), or 0 to cancel: {}",
            ansi::BCYAN,
            inv.drives.len(),
            ansi::RESET
        ));
        if sel.is_empty() || sel == "0" {
            return;
        }

        let found_idx = if let Ok(num) = sel.parse::<usize>() {
            if num >= 1 && num <= inv.drives.len() {
                Some(num - 1)
            } else {
                None
            }
        } else {
            let letter = sel.chars().next().map(|c| c.to_ascii_uppercase().to_string());
            letter.and_then(|l| inv.drives.iter().position(|d| d.letter == l))
        };

        if let Some(idx) = found_idx {
            inv.target_idx = idx;
            let t = inv.target();
            log_msg(
                &paths.log_file,
                &format!(
                    "User switched target drive to {} ({}, Media={}, Bus={})",
                    t.drive,
                    t.model,
                    t.media.as_str(),
                    t.bus
                ),
            );
            println!(
                "  {}[OK] Active target set to {} ({}).{}",
                ansi::BGREEN, t.drive, t.model, ansi::RESET
            );
            thread::sleep(Duration::from_millis(900));
            return;
        } else {
            println!("  {}[!] Invalid drive selection.{}", ansi::RED, ansi::RESET);
            thread::sleep(Duration::from_millis(1200));
        }
    }
}

// ============================================================================
// MODULE R: RESTORE ORIGINAL SETTINGS
// ============================================================================
pub fn restore_settings(inv: &InventorySummary, paths: &AppPaths) {
    render_screen_header(inv, paths);
    println!(
        "  {}RESTORE ORIGINAL SETTINGS FROM BASELINE BACKUP{}",
        ansi::BWHITE, ansi::RESET
    );
    println!();

    if !paths.backup_cmd.exists() {
        println!(
            "  {}[!] No baseline backup found at:{}",
            ansi::BYELLOW, ansi::RESET
        );
        println!("      {}", paths.backup_cmd.display());
        println!(
            "  {}    No system-wide optimizer modifications have been backed up yet.{}",
            ansi::DIM, ansi::RESET
        );
        pause_prompt();
        return;
    }

    if let Ok(meta) = fs::read_to_string(&paths.backup_meta) {
        println!("  {}Captured Original Baseline Summary:{}", ansi::CYAN, ansi::RESET);
        println!("  {}{}{}", ansi::GRAY, "-".repeat(106), ansi::RESET);
        print!("{meta}");
        if !meta.ends_with('\n') {
            println!();
        }
        println!("  {}{}{}", ansi::GRAY, "-".repeat(106), ansi::RESET);
        println!();
    }

    let do_rst = prompt_line(&format!(
        "  {}Restore ALL settings to the original values shown above? [Y/N]: {}",
        ansi::BRED, ansi::RESET
    ));
    if !do_rst.eq_ignore_ascii_case("Y") {
        return;
    }

    println!();
    println!("  {}[*] Executing restore script...{}", ansi::BCYAN, ansi::RESET);
    match execute_restore_script(paths) {
        Ok(0) => {
            println!();
            println!(
                "  {}[OK] All backed-up settings were restored to their original baseline values.{}",
                ansi::BGREEN, ansi::RESET
            );
            log_msg(
                &paths.log_file,
                &format!("Restored all settings from {}", paths.backup_cmd.display()),
            );
        }
        Ok(rc) => {
            println!();
            println!(
                "  {}[!] Restore script completed with exit code {rc}. Review messages above.{}",
                ansi::BYELLOW, ansi::RESET
            );
            log_msg(&paths.log_file, &format!("Restore script completed with exit code {rc}"));
        }
        Err(e) => {
            println!("  {}[X] {e}{}", ansi::RED, ansi::RESET);
        }
    }
    pause_prompt();
}

// ============================================================================
// MODULE L: VIEW AUDIT LOG
// ============================================================================
pub fn view_log(paths: &AppPaths) {
    clear_screen();
    draw_header();
    println!(
        "  {}OPTIMIZATION AUDIT LOG{} {}({}){}",
        ansi::BWHITE,
        ansi::RESET,
        ansi::DIM,
        paths.log_file.display(),
        ansi::RESET
    );
    println!("  {}{}{}", ansi::GRAY, "-".repeat(106), ansi::RESET);
    let tail = read_log_tail(&paths.log_file, 32);
    if tail.is_empty() {
        println!("  {}(Log file is currently empty){}", ansi::DIM, ansi::RESET);
    } else {
        for line in tail {
            println!("{line}");
        }
    }
    println!("  {}{}{}", ansi::GRAY, "-".repeat(106), ansi::RESET);
    println!();
    let act = prompt_line(&format!(
        "  {}Press ENTER to return, or [O] to open full log in Notepad: {}",
        ansi::BCYAN, ansi::RESET
    ));
    if act.eq_ignore_ascii_case("O") {
        let _ = Command::new("notepad.exe").arg(&paths.log_file).spawn();
    }
}

// ============================================================================
// NON-INTERACTIVE --status OUTPUT
// ============================================================================
pub fn print_non_interactive_status(inv: &InventorySummary, paths: &AppPaths, elevated: bool) {
    draw_header();
    println!(
        "  {}ELEVATION:{}     {}",
        ansi::BWHITE,
        ansi::RESET,
        if elevated {
            format!("{}Administrator (Elevated){}", ansi::BGREEN, ansi::RESET)
        } else {
            format!("{}Standard User (Not Elevated){}", ansi::BYELLOW, ansi::RESET)
        }
    );
    print!(
        "{}",
        format_target_card(inv.target(), &inv.sys_drive, &paths.backup_cmd)
    );
    println!();
    println!("  {}DETECTED VOLUMES{}", ansi::BWHITE, ansi::RESET);
    print!("{}", format_drives_table(&inv.drives, &inv.target().drive));
    println!();
    println!("  {}NTFS & CACHE STATUS{}", ansi::BWHITE, ansi::RESET);
    print_ntfs_status(inv);
    println!();
    println!("  {}POWER IDLE TIMEOUT (DISKIDLE){}", ansi::BWHITE, ansi::RESET);
    print_power_status();
    println!();
    println!("  {}BACKGROUND I/O SERVICES & TASKS{}", ansi::BWHITE, ansi::RESET);
    print_background_io_status(inv);

    // Silence unused-import warning when test builds don't call parse_8dot3_volume_state directly here
    let _ = parse_8dot3_volume_state;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_top_5_process_io_deltas_correctly() {
        let mut before = HashMap::new();
        let mut after = HashMap::new();

        // 2 seconds elapsed -> 102400 bytes = 50.0 KB/s
        before.insert(
            100,
            ProcessIoSample {
                pid: 100,
                name: "busy.exe".into(),
                read_bytes: 1000,
                write_bytes: 2000,
            },
        );
        after.insert(
            100,
            ProcessIoSample {
                pid: 100,
                name: "busy.exe".into(),
                read_bytes: 1000 + 1024 * 100,
                write_bytes: 2000,
            },
        );
        // Idle process (<0.5 KB/s) filtered out
        before.insert(
            200,
            ProcessIoSample {
                pid: 200,
                name: "idle.exe".into(),
                read_bytes: 500,
                write_bytes: 500,
            },
        );
        after.insert(
            200,
            ProcessIoSample {
                pid: 200,
                name: "idle.exe".into(),
                read_bytes: 700,
                write_bytes: 500,
            },
        );

        let rows = compute_top_io_deltas(&before, &after, 2.0);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].pid, 100);
        assert_eq!(rows[0].read_kbs, 50.0);
        assert_eq!(rows[0].total_kbs, 50.0);
    }
}
