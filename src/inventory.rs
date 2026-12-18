use std::collections::HashMap;
use std::process::Command;

use crate::models::{system_drive_str, DriveInfo, InventorySummary, MediaType};
use crate::win32::{get_win32_volumes, Win32Volume};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CimDiskMeta {
    pub letter: String,
    pub disk_num: i32,
    pub model: String,
    pub media_raw: String,
    pub bus: String,
    pub rpm: u32,
    pub health: String,
}

const PS_INVENTORY_SCRIPT: &str = r#"
$ErrorActionPreference = 'SilentlyContinue'
$physList = @(Get-PhysicalDisk)
$diskList = @(Get-Disk)
$partList = @(Get-Partition | Where-Object { $_.DriveLetter })
$wmiDisks = @(Get-CimInstance Win32_DiskDrive)
$wmiLinks = @(Get-CimInstance Win32_LogicalDiskToPartition)
$wmiParts = @(Get-CimInstance Win32_DiskPartition)
$vols = @(Get-Volume | Where-Object { $_.DriveLetter })

foreach ($v in ($vols | Sort-Object DriveLetter)) {
    $dl = ([string]$v.DriveLetter).Trim().ToUpper()
    if ([string]::IsNullOrWhiteSpace($dl)) { continue }
    $diskNum = $null
    $part = $partList | Where-Object { ([string]$_.DriveLetter).Trim().ToUpper() -eq $dl } | Select-Object -First 1
    if ($part) {
        $diskNum = [int]$part.DiskNumber
    } else {
        $lnk = $wmiLinks | Where-Object { $_.Dependent.DeviceID -eq "${dl}:" } | Select-Object -First 1
        if ($lnk) {
            $wp = $wmiParts | Where-Object { $_.DeviceID -eq $lnk.Antecedent.DeviceID } | Select-Object -First 1
            if ($wp) { $diskNum = [int]$wp.DiskIndex }
        }
    }

    $pd = $null; $gd = $null; $wd = $null
    if ($null -ne $diskNum) {
        $pd = $physList | Where-Object { "$($_.DeviceId)" -eq "$diskNum" } | Select-Object -First 1
        $gd = $diskList | Where-Object { $_.Number -eq $diskNum } | Select-Object -First 1
        $wd = $wmiDisks | Where-Object { [int]$_.Index -eq $diskNum } | Select-Object -First 1
    }

    $model = if ($pd -and $pd.FriendlyName) { $pd.FriendlyName }
             elseif ($gd -and $gd.FriendlyName) { $gd.FriendlyName }
             elseif ($wd -and $wd.Model) { $wd.Model }
             else { 'Generic Disk Drive' }
    $model = ($model -replace '[\|\r\n]', ' ').Trim()

    $media = if ($pd -and $pd.MediaType) { "$($pd.MediaType)" } else { 'Unspecified' }
    $rpmVal = 0
    if ($pd -and $pd.SpindleSpeed -and "$($pd.SpindleSpeed)" -match '^\d+$') {
        $rpmVal = [int]$pd.SpindleSpeed
    }
    $bus = if ($pd -and $pd.BusType) { "$($pd.BusType)" }
           elseif ($gd -and $gd.BusType) { "$($gd.BusType)" }
           elseif ($wd -and $wd.InterfaceType) { "$($wd.InterfaceType)" }
           else { 'Unknown' }
    $bus = ($bus -replace '[\|\r\n]', ' ').Trim()

    $health = if ($pd -and $pd.HealthStatus) { "$($pd.HealthStatus)" }
              elseif ($wd -and $wd.Status -eq 'OK') { 'Healthy' }
              else { 'Unknown' }
    $health = ($health -replace '[\|\r\n]', ' ').Trim()

    $dOut = if ($null -ne $diskNum) { $diskNum } else { -1 }
    Write-Output "$dl|$dOut|$model|$media|$bus|$rpmVal|$health"
}
"#;

pub fn parse_cim_inventory_lines(raw: &str) -> HashMap<String, CimDiskMeta> {
    let mut map = HashMap::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let parts: Vec<&str> = trimmed.split('|').collect();
        if parts.len() < 7 {
            continue;
        }
        let letter = parts[0].trim().to_ascii_uppercase();
        if letter.is_empty() {
            continue;
        }
        let disk_num = parts[1].trim().parse::<i32>().unwrap_or(-1);
        let model = {
            let m = parts[2].trim();
            if m.is_empty() { "Generic Disk Drive" } else { m }
        }
        .to_string();
        let media_raw = parts[3].trim().to_string();
        let bus = {
            let b = parts[4].trim();
            if b.is_empty() { "Unknown" } else { b }
        }
        .to_string();
        let rpm = parts[5].trim().parse::<u32>().unwrap_or(0);
        let health = {
            let h = parts[6].trim();
            if h.is_empty() { "Unknown" } else { h }
        }
        .to_string();

        map.insert(
            letter.clone(),
            CimDiskMeta {
                letter,
                disk_num,
                model,
                media_raw,
                bus,
                rpm,
                health,
            },
        );
    }
    map
}

pub fn query_cim_disk_meta() -> HashMap<String, CimDiskMeta> {
    let output = Command::new("powershell")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", PS_INVENTORY_SCRIPT])
        .output();
    match output {
        Ok(out) => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            parse_cim_inventory_lines(&stdout)
        }
        Err(_) => HashMap::new(),
    }
}

pub fn build_drive_list(
    win32_vols: &[Win32Volume],
    cim_map: &HashMap<String, CimDiskMeta>,
    sys_drive: &str,
) -> Vec<DriveInfo> {
    let sys_letter = sys_drive.trim_end_matches(':').to_ascii_uppercase();
    let mut drives = Vec::new();
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;

    for v in win32_vols {
        let meta = cim_map.get(&v.letter);
        let rpm = meta.map(|m| m.rpm).unwrap_or(0);
        let media_raw = meta.map(|m| m.media_raw.as_str()).unwrap_or("Unspecified");
        let media = MediaType::parse(media_raw, rpm);

        // Skip removable flash media unless it reports as rotational HDD.
        if v.is_removable && media != MediaType::Hdd {
            continue;
        }

        let size_gb = if v.size_bytes > 0 {
            ((v.size_bytes as f64 / GB) * 10.0).round() / 10.0
        } else {
            0.0
        };
        let free_gb = ((v.free_bytes as f64 / GB) * 10.0).round() / 10.0;
        let free_pct = if v.size_bytes > 0 {
            ((v.free_bytes as f64 / v.size_bytes as f64) * 100.0).round() as u32
        } else {
            0
        };

        drives.push(DriveInfo {
            drive: v.drive.clone(),
            letter: v.letter.clone(),
            label: v.label.clone(),
            disk_num: meta.map(|m| m.disk_num).unwrap_or(-1),
            model: meta
                .map(|m| m.model.clone())
                .unwrap_or_else(|| "Generic Disk Drive".to_string()),
            media,
            bus: meta
                .map(|m| m.bus.clone())
                .unwrap_or_else(|| "Unknown".to_string()),
            rpm,
            fs: v.fs.clone(),
            size_gb,
            free_gb,
            free_pct,
            health: meta
                .map(|m| m.health.clone())
                .unwrap_or_else(|| "Unknown".to_string()),
            is_sys: v.letter.eq_ignore_ascii_case(&sys_letter),
        });
    }

    drives
}

pub fn select_best_target_index(drives: &[DriveInfo], preferred_drive: Option<&str>) -> Option<usize> {
    if drives.is_empty() {
        return None;
    }
    if let Some(pref) = preferred_drive {
        let pref_letter = pref
            .trim()
            .trim_end_matches(['\\', '/'])
            .trim_end_matches(':')
            .to_ascii_uppercase();
        if let Some(idx) = drives
            .iter()
            .position(|d| d.letter.eq_ignore_ascii_case(&pref_letter))
        {
            return Some(idx);
        }
        return None;
    }

    drives
        .iter()
        .position(|d| d.media == MediaType::Hdd && !d.is_sys)
        .or_else(|| drives.iter().position(|d| d.media == MediaType::Hdd))
        .or_else(|| {
            drives
                .iter()
                .position(|d| d.media == MediaType::Unspecified && !d.is_sys)
        })
        .or_else(|| drives.iter().position(|d| d.media == MediaType::Unspecified))
        .or(Some(0))
}

pub fn detect_inventory(preferred_drive: Option<&str>) -> Result<InventorySummary, String> {
    let sys_drive = system_drive_str();
    let win32_vols = get_win32_volumes();
    let cim_map = query_cim_disk_meta();
    let drives = build_drive_list(&win32_vols, &cim_map, &sys_drive);

    if drives.is_empty() {
        return Err("No local fixed volumes were detected.".to_string());
    }

    let target_idx = select_best_target_index(&drives, preferred_drive).ok_or_else(|| {
        format!(
            "Requested target drive '{}' was not found among local volumes.",
            preferred_drive.unwrap_or("")
        )
    })?;

    let sys_media = drives
        .iter()
        .find(|d| d.is_sys)
        .map(|d| d.media.as_str().to_string())
        .unwrap_or_else(|| "Unknown".to_string());
    let has_any_ssd = drives.iter().any(|d| d.media == MediaType::Ssd);

    Ok(InventorySummary {
        drives,
        target_idx,
        sys_drive,
        sys_media,
        has_any_ssd,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cim_inventory_lines_including_unknown_rpm() {
        let raw = "C|0|MTFDDAK256TBN|SSD|SATA|0|Healthy\n\
                   D|1|ST1000LM035|Unspecified|SATA|5400|Healthy\n\
                   E|2|Seagate BUP Slim|Unspecified|USB|0|Healthy\n";
        let map = parse_cim_inventory_lines(raw);
        assert_eq!(map.len(), 3);
        assert_eq!(map["C"].disk_num, 0);
        assert_eq!(map["C"].media_raw, "SSD");
        assert_eq!(map["D"].rpm, 5400);
        assert_eq!(map["E"].bus, "USB");
    }

    #[test]
    fn filters_removable_non_hdd_and_selects_secondary_hdd_first() {
        let vols = vec![
            Win32Volume {
                drive: "C:".into(),
                letter: "C".into(),
                is_removable: false,
                label: "Windows".into(),
                fs: "NTFS".into(),
                size_bytes: 256 * 1024 * 1024 * 1024,
                free_bytes: 100 * 1024 * 1024 * 1024,
            },
            Win32Volume {
                drive: "D:".into(),
                letter: "D".into(),
                is_removable: false,
                label: "Storage".into(),
                fs: "NTFS".into(),
                size_bytes: 1000 * 1024 * 1024 * 1024,
                free_bytes: 500 * 1024 * 1024 * 1024,
            },
            Win32Volume {
                drive: "F:".into(),
                letter: "F".into(),
                is_removable: true,
                label: "USBSTICK".into(),
                fs: "FAT32".into(),
                size_bytes: 32 * 1024 * 1024 * 1024,
                free_bytes: 16 * 1024 * 1024 * 1024,
            },
        ];
        let cim = parse_cim_inventory_lines(
            "C|0|NVMe SSD|SSD|NVMe|0|Healthy\n\
             D|1|WD Blue 1TB|HDD|SATA|7200|Healthy\n\
             F|3|SanDisk Ultra|Unspecified|USB|0|Healthy\n",
        );
        let list = build_drive_list(&vols, &cim, "C:");
        assert_eq!(list.len(), 2);
        let idx = select_best_target_index(&list, None).unwrap();
        assert_eq!(list[idx].drive, "D:");
        assert_eq!(select_best_target_index(&list, Some("c:")), Some(0));
    }
}
