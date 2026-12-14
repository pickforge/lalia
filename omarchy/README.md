# Pickforge Lalia for Omarchy

Omarchy shell plugin that adds a Lalia bar icon and a panel for history, the dictionary, and timings.

`scripts/install.sh` copies `manifest.json` and `Panel.qml` to `~/.config/omarchy/plugins/pickforge.lalia/` when Omarchy is installed, and updates an existing `~/.config/omarchy/plugins/pickforge.pickscribe/` folder for backward compatibility.

Enable it once with `omarchy plugin enable pickforge.lalia`. The icon appears in the right section of the bar.

Run the panel with the stub from the repository root to keep the test off your screen.

```sh
stub_dir="$(mktemp -d)"
ln -s "$PWD/omarchy/dev/lalia-stub" "$stub_dir/lalia"
PATH="$stub_dir:$PATH" scripts/omarchy-lab up
```
