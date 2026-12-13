# ReRAC2 on muOS

**ALPHA. Expect crashes, gameplay bugs, and incomplete campaign progression.**
Back up saves you want to keep before updating.

The player setup has been tested on the Anbernic RG35XX H and RG40XX H
with muOS 2606.0 Andromeda.
You need PortMaster, Westonpack 0.2, and an ISO made from your own North
American Ratchet & Clank: Going Commando PS2 disc (SCUS-97268, revision 2.00).
Use a plain ISO file. The package contains the port software.

## Install over Wi-Fi

1. Download [rerac2.source.json](https://raw.githubusercontent.com/adamfaulkner/rerac2/refs/heads/handheld/portmaster/rerac2.source.json)
   and save it as `MUOS/PortMaster/config/rerac2.source.json` on the muOS
   system card. On the handheld this is
   `/mnt/mmc/MUOS/PortMaster/config/rerac2.source.json`.
2. Connect to Wi-Fi and reopen PortMaster. In **Options**, enable
   **Experimental Ports** and select **Update Ports** to fetch the catalog.
3. Find **ReRAC2** under **All Ports** and choose **Install**. The source is
   named **ReRAC2 Alpha**.

For an offline install, download `rerac2.zip` from
[GitHub Releases](https://github.com/adamfaulkner/rerac2/releases), copy it
intact to `ports/autoinstall/` on the card PortMaster uses for Ports, and
open PortMaster.

## Add your disc and play

1. On the card PortMaster uses for Ports, put your ISO in `ports/rerac2-user/disc/`. Create those folders
   if needed. Leave only one ISO in the folder. Allow about 9 GiB free
   before copying the ISO, or 5 GiB free once it is on the card.
2. Open **ReRAC2** from **Ports**. Keep the device on until the launcher
   finishes copying and verifying. This took about nine to ten minutes on the
   tested cards. After the game starts, you can remove
   the ISO from the SD card. Keep your original copy in case you need to
   repair the installation.
3. Press **Menu + Start** to return to Ports. You can also hold
   **Start + Select** for two seconds. Wait for saves to finish before
   removing the card.

If setup is interrupted, launch again with the ISO in place. The launcher
starts incomplete copying again. If the game data is damaged and setup
does not start automatically, move `data/` and any `previous-data/` from
`ports/rerac2-user/` to a backup location, put your ISO back in `disc/`,
and launch again. Leave `memcard/` and `settings.toml` where they are. If Westonpack is missing, install it in
PortMaster's Runtime Manager. See the [PortMaster runtime guide](https://portmaster.games/installation/runtimes/)
for offline setup. If the game stops unexpectedly, look for `log.txt` in
`ports/rerac2-user/`.

## Update and keep your saves

Close the game before updating. With Wi-Fi connected, open PortMaster and
use **Options → Update Ports** to refresh the catalog if needed. When
**Manage Ports** shows an update for **ReRAC2**, select the port and choose
**Reinstall** to apply it. The same source file supplies future updates.
For offline updates, install the new ZIP through `ports/autoinstall/`. To
back up or move your saves and settings, copy `memcard/` and
`settings.toml` from `ports/rerac2-user/` with the game closed.
On muOS, PortMaster manages `ROMS/Ports/ReRAC2.sh` and `ports/rerac2/`.
Keep `ports/rerac2-user/` when removing or reinstalling the port. The first
launch of an upgrade copies your existing saves and settings. It can also
import the old game data when the `disc/` folder is empty. Keep the old
installation and its player files until the import completes.

ReRAC2 is an unofficial port. Thanks to the ReRAC contributors and to
Insomniac Games for Going Commando. Component licenses are in `licenses/`.
