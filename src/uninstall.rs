//! Remove only files that match this installation. Never walk user data or follow an
//! unrelated unit or plugin link, even when the user confirms removal.
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};

use crate::{config, control, update};

pub fn command(dry_run: bool, yes: bool) -> Result<()> {
    let binary = std::env::current_exe()?;
    let _lock = update::lock_installation(&binary)?;
    let config = config::config_dir().parent().unwrap().canonicalize()?;
    let unit = config.join("systemd/user/lalia.service");
    let files = plan(&binary, &config, &unit)?;
    println!("Stop the Lalia user service and remove:");
    for file in &files {
        println!("  {}", file.display());
    }
    println!("Keep settings, keys, history, dictionary, models and backups.");
    if dry_run {
        return Ok(());
    }
    if !yes {
        bail!("nothing changed. Confirm with lalia uninstall --yes");
    }
    let loaded = systemctl(&[
        "show",
        "--property=FragmentPath",
        "--value",
        "lalia.service",
    ])?;
    if !Path::new(loaded.trim_end())
        .canonicalize()
        .is_ok_and(|path| path == unit)
    {
        bail!("systemd is not using {}", unit.display());
    }
    control::check_idle()?;
    systemctl(&["stop", "lalia.service"])?;
    // A stop hook or a concurrent edit may have changed the files.
    update::check_running_binary(&binary)?;
    if plan(&binary, &config, &unit)? != files {
        bail!("installation changed while stopping Lalia. Check the files and try again");
    }
    for file in files {
        fs::remove_file(&file).with_context(|| format!("cannot remove {}", file.display()))?;
        if file.ends_with("manifest.json") {
            // Only an empty widget directory can go. Extra files belong to the user.
            let _ = fs::remove_dir(file.parent().unwrap());
        }
    }
    systemctl(&["daemon-reload"])?;
    println!("Lalia uninstalled.");
    Ok(())
}

fn systemctl(args: &[&str]) -> Result<String> {
    let output = Command::new("systemctl")
        .arg("--user")
        .args(args)
        .output()
        .context("cannot run systemctl --user")?;
    if !output.status.success() {
        bail!(
            "systemctl --user {} failed: {}",
            args[0],
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(String::from_utf8(output.stdout)?)
}

fn matches_file(path: &Path, expected: &str) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_file())
        && fs::read(path).is_ok_and(|data| data == expected.as_bytes())
}

fn matches_unit(unit: &Path, binary: &Path) -> bool {
    let path = binary.to_string_lossy();
    // v0.4.0 kept the old project URL and added an alias to the v0.3 unit.
    let old = include_str!("../packaging/pickscribe.service")
        .replace("PickScribe", "Pickforge Lalia")
        .replace("@BIN@", &path)
        + "Alias=pickscribe.service\n";
    matches_file(unit, &update::SERVICE_UNIT.replace("@BIN@", &path)) || matches_file(unit, &old)
}

fn plan(binary: &Path, config: &Path, unit: &Path) -> Result<Vec<PathBuf>> {
    if binary.file_name().is_none_or(|name| name != "lalia")
        || !matches_unit(unit, binary)
        || unit.canonicalize()? != unit
    {
        bail!(
            "no matching Lalia installer unit at {}. Keep this installation unchanged",
            unit.display()
        );
    }

    let mut files = Vec::new();
    let units = unit.parent().unwrap();
    for (alias, target) in [
        (binary.with_file_name("pickscribe"), binary),
        (units.join("pickscribe.service"), unit),
        (
            units.join("graphical-session.target.wants/pickscribe.service"),
            unit,
        ),
        (
            units.join("graphical-session.target.wants/lalia.service"),
            unit,
        ),
    ] {
        let parent = alias.parent().unwrap();
        if parent.canonicalize().is_ok_and(|p| p == parent)
            && let Ok(link) = fs::read_link(&alias)
            && parent.join(link).canonicalize().is_ok_and(|p| p == target)
        {
            files.push(alias);
        }
    }

    for id in ["pickforge.lalia", "pickforge.pickscribe"] {
        let dir = config.join("omarchy/plugins").join(id);
        if !dir.canonicalize().is_ok_and(|p| p == dir) {
            continue;
        }
        let panel = dir.join("Panel.qml");
        let manifest = dir.join("manifest.json");
        if matches_file(
            &panel,
            &include_str!("../omarchy/Panel.qml").replace("pickforge.lalia", id),
        ) && matches_file(
            &manifest,
            &include_str!("../omarchy/manifest.json").replace("pickforge.lalia", id),
        ) {
            files.extend([panel, manifest]);
        }
    }
    files.extend([unit.to_owned(), binary.to_owned()]);
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn removal_requires_the_matching_unit_and_leaves_custom_files_alone() {
        let root = std::env::temp_dir().join(format!("lalia-uninstall-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let root = root.canonicalize().unwrap();
        let binary = root.join("lalia");
        let unit = root.join("lalia.service");
        let plugin = root.join("omarchy/plugins/pickforge.lalia");
        fs::create_dir_all(&plugin).unwrap();
        fs::write(&binary, b"program").unwrap();
        fs::write(&unit, "[Service]\nExecStart=/other/lalia\n").unwrap();
        assert!(plan(&binary, &root, &unit).is_err());

        fs::write(
            &unit,
            update::SERVICE_UNIT.replace("@BIN@", binary.to_str().unwrap()),
        )
        .unwrap();
        let alias = root.join("pickscribe");
        symlink("lalia", &alias).unwrap();
        symlink("other.service", root.join("pickscribe.service")).unwrap();
        fs::write(
            plugin.join("manifest.json"),
            include_str!("../omarchy/manifest.json"),
        )
        .unwrap();
        fs::write(plugin.join("Panel.qml"), "custom panel").unwrap();
        assert_eq!(plan(&binary, &root, &unit).unwrap(), [alias, unit, binary]);
        fs::remove_dir_all(root).unwrap();
    }
}
