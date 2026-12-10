# Clinical Hours Tracker

An app for psychology trainees to log practicum hours session by session and get AAPI-ready
totals, with a one-click Excel export for the APPIC application. It runs on **Windows** and **Mac**.

Log a session in a few seconds (from the window, or from the tray / menu-bar icon), keep
clients, groups, supervisors and semesters organized, and watch your hours add up. The AAPI
Summary rolls everything into the categories, columns and demographics the AAPI asks for.

> **Not affiliated with APPIC.** The hour rules below come from APPIC's
> [Practicum Hours Tracking Guide](https://www.appic.org/Portals/0/Website%20docs/AAPI_Prac_Hrs%20_Tracking_Guide_%20Sept%2010_2026.pdf)
> (September 2026). Your Director of Clinical Training decides which hours count, so check
> your totals with them before you apply.

## Install

Go to the [**Releases**](../../releases/latest) page and download the file for your computer.
You don't need an account or any other software.

### Windows 10 or 11

1. Download **`Clinical.Hours.Tracker_…_x64-setup.exe`**.
2. Double-click it. It installs for your user only, so it doesn't ask for an administrator password.
3. Windows may show a blue **"Windows protected your PC"** box. This appears for any app that
   isn't from a big publisher. Click **More info**, then **Run anyway**.
4. Clinical Hours Tracker opens when it's done. Later, find it in the Start menu.

Closing the window keeps Clinical Hours Tracker running in the system tray (the ^ area next to the clock),
so Quick Log is one click away. To quit, right-click the tray icon and choose **Quit**.
To uninstall, use **Settings → Apps**. Uninstalling never deletes your data folder.

### Mac (macOS 11 or later, Apple silicon or Intel)

1. Download the **`.dmg`**, open it and drag **Clinical Hours Tracker** into **Applications**.
2. Open it from Applications. The first time, macOS says it can't check the app for malware,
   because the app isn't notarized by Apple. Click **Done** (not "Move to Trash").
3. Open **System Settings → Privacy & Security**, scroll down, and click **Open Anyway** next
   to the Clinical Hours Tracker message. Confirm with your password or Touch ID.

You only do this once. Closing the window keeps the app in the menu bar; quit from its menu.

### Updating

Download the new version from Releases and install it over the old one. Your data stays put,
and the database upgrades itself (with a backup first) when its format changes.

## Privacy first

Everything stays on your computer. There is no account, sync, network access or analytics.
The first launch asks where to keep your data (default: `Documents\APPIC Tracker Data` on
Windows, `~/Documents/APPIC Tracker Data` on a Mac). That folder holds one SQLite database
(`tracker.db`), daily backups (the newest 30) and Excel exports. You can move it later in Setup.

- **Use pseudonyms or codes only.** Never enter client names, birthdates or contact details.
- The app refuses to keep data inside its own install folder, and `.gitignore` blocks
  database and spreadsheet files, so client data can't end up in this repository by accident.
- A small `config.json` stores only the paths of your data and export folders, plus your
  appearance settings (`%APPDATA%\APPIC Hours\` on Windows, `~/Library/Application Support/APPIC Hours/` on a Mac).

## What's in it

| Page | What it does |
|---|---|
| **Log** | Pick a client (or tap a recent one), tap a duration, press Enter. Defaults remember what you used last. **Undo** for 15 seconds. "To Confirm" lists recurring and planned sessions whose date has come (✓ counts it, ✗ drops it). "This Week" shows a running breakdown. |
| **Sessions** | Every session, filterable by type, semester, activity, day or search, with a year-long **activity heatmap**. Double-click to edit; select several to edit or delete together. |
| **Clients** | Therapy and assessment clients (assessment clients grouped by site), groups, families and couples, each with sessions, demographics, reports and an open/closed status. Each group, family or couple can list its **members** (initials, demographics, notes); they show under it, not as clients. Changing its type also updates its past and recurring sessions. **Batch Add Clients** is a spreadsheet-style grid: paste from Excel or Google Sheets, or import CSV/XLSX. |
| **Supervisors** | Each supervisor's sessions and hours (individual vs. group). |
| **Calendar** | Month, week and year views of logged, planned and recurring sessions. |
| **Recurring** | Weekly sessions that show up under To Confirm on their date; pause or delete them. |
| **AAPI Summary** | Every AAPI category with Doctoral / Terminal Master's / Total columns, demographics, instruments, sites, anticipated hours, **Goals** with projected finish dates, and a weekly chart. Pick an "as of" date, or use **Sept 30 Cutoff**. **Export to Excel**. |
| **Setup** | Sites, supervisors, semesters, assessment instruments, internship start date, **appearance** (light, dark or match the system, and the color of each category: pick a preset such as Colorblind-safe, or set any hex code), data and export folders, backups. |
| **Quick Log** | Click the tray / menu-bar icon to log a session without opening the main window. |

You also get:

- **Batch Add Sessions**: one client, many dates, added one at a time, as a weekly series, or pasted ("9/2, 9/9, 9/16"). It saves all or nothing.
- **Weekly recap**: the first time you open the app after Friday 11:59 PM, a "week in review" card shows that Saturday–Friday's hours, sessions and highlights.
- **Semesters**: add each semester's first day in Setup. Each runs until the next one starts, and its supervisor is detected from your supervision sessions.
- **Excel export**: AAPI Summary, Demographics, Instruments, Sites, Anticipated, Specify notes, Sessions, Semesters, Clients, Groups, Reports, Supervisors and Settings sheets. Every sheet honors the "as of" date.

### How hours are counted

- **Rounding.** Following APPIC, the AAPI Summary, Goals and export round each session up to
  the next 15 minutes (a 50-minute session counts as 1.00 hour). The Log and Sessions pages
  show the time you actually entered.
- **Cutoff.** The AAPI counts hours accrued through **September 30** of the year you apply.
  Use **Sept 30 Cutoff** before exporting, and put later hours in the AAPI's anticipated
  section (the Anticipated tab helps).
- **Planned sessions.** A session dated in the future doesn't count until you confirm it happened.
- **Direct contact** = intervention + assessment.
- **Research settings.** APPIC counts assessment or intervention done in a research context
  only if your DCT confirms it meets your program's practicum requirements.
- **Group, family and couple members.** The demographics count each member you've recorded as
  a separate client, as APPIC asks, once there's a session. Someone who is also an individual
  client, or in two groups, is counted twice. Hours and the number of groups don't change.

### Keyboard shortcuts

Use **Ctrl** on Windows and **⌘** on a Mac.

| Shortcut | Action |
|---|---|
| Ctrl 1 – 8 | Log, Sessions, Clients, Supervisors, Calendar, Recurring, AAPI Summary, Setup |
| Ctrl Alt 1 – 4 | New Intervention / Assessment / Supervision / Support session |
| Ctrl Shift N | Batch Add Sessions |
| Ctrl Shift K | New Client |
| Ctrl Shift R | Weekly Recap |
| Ctrl E | Export to Excel |
| Enter / Esc | Save / close the open sheet |

**Close vs. delete:** closing a case keeps every hour and hides the client from quick log.
Deleting permanently removes the client and all of their sessions, reports and recurring
sessions. The confirmation lists exactly what will go.

## For developers

Clinical Hours Tracker is a [Tauri 2](https://tauri.app) app: a Rust core and a small static web UI
(Preact + htm, vendored, no bundler or Node needed).

```
core/          tracker_core: SQLite schema and migrations, Repo (all validation), AAPI rollup,
               goals, semesters, weekly recap, batch parsing, XLSX reader/writer, export, config
core/tests/    tests for the core
app/           the desktop shell: window, tray + Quick Log popup, and one `api` command
ui/            index.html, styles.css and js/ (one file per page)
.github/       release workflow
```

You need [Rust](https://rustup.rs) 1.92 or later and the Tauri CLI
(`cargo install tauri-cli --version "^2" --locked`). On Windows, also the
[Tauri prerequisites](https://tauri.app/start/prerequisites/) (MSVC build tools; WebView2 ships with Windows 10/11).

```bash
cargo test -p tracker_core          # core tests
cd app && cargo tauri dev           # run the app
cd app && cargo tauri build         # build an installer for this computer
```

### Try it with demo data

```bash
mkdir -p /tmp/appic-demo
cargo run -p tracker_core --bin selftest -- seed /tmp/appic-demo/tracker.db
cd app && APPIC_TRACKER_DATA=/tmp/appic-demo cargo tauri dev
```

`APPIC_TRACKER_DATA` points the app at another data folder for that launch only. The demo has
made-up sites, clients, groups, supervisors, semesters, recurring sessions and a few months
of sessions.

### Releasing

Bump `version` in `app/tauri.conf.json`, commit, then push a tag:

```bash
git tag v1.0.1 && git push origin v1.0.1
```

GitHub Actions runs the core tests, builds the Windows installer and a universal Mac `.dmg`,
and attaches them to a **draft** release. Check it on the Releases page, then click **Publish**.
The builds aren't code-signed, which is why first-time users see the warnings described under
[Install](#install).

## License

[MIT](LICENSE). The software comes with no warranty, and you're responsible for checking
that the hours you report are accurate.
