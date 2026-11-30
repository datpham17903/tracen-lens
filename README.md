# Tracen Lens — Umamusume UI Overlays

A [Hachimi Edge](https://hachimi.noccu.art) plugin for Umamusume that adds passive quality-of-life overlays directly inside the game's native UI:

1. **Parent Affinity Score:** Shows the exact numeric affinity points right next to the △ / ○ / ◎ icon during Legacy/Parent selection (and appends the number on Affinity-sorted parent cards).
2. **Career Energy (`current / max` + Training Delta):** Displays your current and maximum energy (e.g. `74 / 100`, `92 / 120`, `100 / 100 (-21)`, `80 / 100 (+5)`) centered inside the inner 7-color Career energy bar, automatically re-centering whenever max energy increases and showing the exact `+/-` energy delta when previewing a training (Speed, Stamina, Power, Guts, Wit).
3. **Compact Sparks View:** Replaces tall scrolling spark trees in both the **Sparks List** (2 parents) and **Sparks Detail / Tree** (1 parent + grandparents) with an auto-fitted multi-column layout that groups duplicate White Sparks per parent with per-generation breakdown (`6★ 3/2/1`, `5★ 3/-/2`, `3/-/-`, `-/2/-`, `-/-/1`) alongside Blue/Pink totals.

It is **passive and read-only**: it reads values the game already holds in memory and annotates the UI. It sends no network traffic (aside from the optional GitHub update check) and never alters game state.

---

## Install

1. Download `tracen_lens.dll` from the [latest release](../../releases/latest).
2. Put it in your game's `hachimi` folder, next to `config.json`:
   ```
   ...\UmamusumePrettyDerby\hachimi\tracen_lens.dll
   ```
3. Open `hachimi\config.json` and add the plugin to `load_libraries`:
   ```json
   { "load_libraries": ["hachimi\\tracen_lens.dll"] }
   ```
   If `load_libraries` already lists something, add this as another entry in the array.
4. Restart the game.
5. Open the Hachimi menu and look for **Tracen Lens** (all overlays are **enabled by default**).

Requires Hachimi Edge with plugin API v3 or newer. Windows only.

## Settings

All in the Hachimi menu, saved automatically to `hachimi\tracen_lens.json`:

| Setting | Meaning |
|---|---|
| **Enabled** | Master switch. On by default. |
| **Show Parent Affinity score** | Show the exact numeric affinity next to the △ / ○ / ◎ icon in Legacy selection. |
| **Show Affinity score on parent cards** | Append the numeric affinity score onto Affinity-sorted parent cards. |
| **Show Career Energy (current / max)** | Show `{current} / {max}` (plus training `+/-` delta) centered inside the 7-color Career energy bar. |
| **Compact Sparks List (2 parents)** | Compact auto-fitted Sparks List (`DialogSingleModeFactorList`) with `P/G1/G2` white-spark deduplication. |
| **Compact Sparks Detail (1 parent + GPs)** | Compact auto-fitted 1-parent Sparks tree (`PartsFactorTree`) in Veteran/Parent detail dialogs. |
| **Sparks text - / + / Reset** | Scale Compact Sparks text (`0.70x`–`1.50x`, default `1.00x`). |
| **Affinity font / X / Y / Reset** | Adjust font size (12–64) and X/Y position offset (`-300` to `300`) for the affinity label. |
| **Energy font / X / Y / Reset** | Adjust font size (12–64) and X/Y position offset (`-300` to `300`) for the energy label. |
| **Debug logging** | Extra placement and value logs in `hachimi.log`. Off by default. |
| **Check for updates on startup** | Asks GitHub for the latest release. Read-only, on by default. |
| **Auto-download updates** | Fetches a new build without asking. **Off by default**. |

## Updates

The menu shows whether you're up to date and has a **Check for updates** button. When a newer release exists, a **Download update** button appears.

Windows will not let a loaded DLL be overwritten, so a download is saved beside the plugin as `tracen_lens.dll.new` and swapped in at the next startup. Restart the game twice to finish installing an update. Downloads are HTTPS-only, restricted to GitHub hosts, and rejected unless the file is actually a Windows DLL.

## Building it yourself

```bash
cargo build --release
```

Output lands at `target/release/tracen_lens.dll`. Needs a Rust toolchain with the `x86_64-pc-windows-msvc` target. CI runs `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, and `cargo build --release` on every push.

## Caution

This is a game mod. It only reads data the game already has in memory and renders local UI text, but you run it at your own risk and should respect the game's terms of service.
