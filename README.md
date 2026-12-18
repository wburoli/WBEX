# 💽 WBEX — Windows Storage Optimizer

> **Zero-dependency native Rust Windows 11 HDD & SSD performance optimizer, S.M.A.R.T. health monitor, and reversible tuning suite (~647 KB).**

![Rust](https://img.shields.io/badge/Built%20With-Rust-000000?style=flat-square&logo=rust)
![Platform](https://img.shields.io/badge/Platform-Windows%2011-18181B?style=flat-square)
![License](https://img.shields.io/badge/License-MIT-3F3F46?style=flat-square)

---

## 🚀 How to Use

1. **Launch `WBEX.exe`**
   - Double-click **`WBEX.exe`** and accept the **UAC Administrator** prompt (Admin rights are needed for NTFS `fsutil`, `powercfg`, `defrag`, `chkdsk`, and S.M.A.R.T. counters).
   - WBEX automatically scans all fixed/USB volumes, selects your best non-OS HDD target if present, and shows the **Target Drive** status card.
2. **Pick the Right Drive (`[9]`)**
   - Press **`9`** to view every detected drive (`C:`, `D:`, `E:`, etc.), media type (`HDD` / `SSD`), bus, and free space, and switch your active target drive anytime.
3. **Run One-Click Safe Optimization (`[1]`) or Individual Modules (`[2]`–`[8]`)**
   - **`[1]` Quick Safe Optimization**: Creates a baseline backup first, applies NTFS `disablelastaccess` & MFT `memoryusage`, sets HDD spin-down `DISKIDLE`, tunes SysMain/telemetry, and offers Defrag/TRIM.
   - **`[2]` Defrag / TRIM**: Analyze (`/A`), Optimize (`/O`), Deep (`/D`), MFT (`/OnlyMetadata`), or safe SSD **TRIM** (`/L`) — SSDs are automatically guarded against mechanical defrag.
   - **`[3]`–`[5]`**: Fine-tune NTFS I/O, `powercfg` spin-down presets (`Optimal`, `AlwaysOn`, `Conservative`), and background thrashing services/pagefile.
   - **`[6]`–`[8]`**: View live S.M.A.R.T. reliability counters, 3-second disk latency & top-5 process I/O usage, run `winsat disk`, or run online `chkdsk /scan`.
4. **Restore Original Settings (`[R]`) & Audit Log (`[L]`)**
   - Before making changes, WBEX saves `%ProgramData%\HDD_Performance_Optimizer\restore_settings.cmd`. Press **`R`** anytime to inspect your backup summary and revert every change, or **`L`** to view `optimizer.log`.

### CLI Options
```text
WBEX.exe [OPTIONS]
  (default)          Launch interactive UAC-elevated optimizer
  --status           Print detected drives and target card without entering menu
  --no-elevate       Skip automatic UAC relaunch
  --drive <LETTER>   Pre-select target drive letter
  --help, -h         Show CLI help
```

---

## 🛠️ Build From Source

```bash
cargo test
cargo build --release
```

---

## 📄 License

Open source under the [MIT License](LICENSE). Built by **wburoli**.
