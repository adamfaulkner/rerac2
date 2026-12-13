# ReRAC2 on muOS

The player setup has been tested on the Anbernic RG35XX H and RG40XX H
with muOS 2606.0 Andromeda.
You need PortMaster, Westonpack 0.2, and an ISO made from your own North
American Ratchet & Clank: Going Commando PS2 disc (SCUS-97268, revision 2.00).
Use a plain ISO file. The package contains the port software.

1. Copy `rerac2.zip` into `ports/autoinstall/` on the card PortMaster uses
   for Ports and open PortMaster. Keep the ZIP intact.
2. On that same card, put your ISO in `ports/rerac2-user/disc/`. Create those folders
   if needed. Leave only one ISO in the folder. Allow about 9 GiB free
   before copying the ISO, or 5 GiB free once it is on the card.
3. Open **ReRAC2** from **Ports**. Keep the device on until the launcher
   finishes copying and verifying. This took about nine to ten minutes on the
   tested cards. After the game starts, you can remove
   the ISO from the SD card. Keep your original copy in case you need to
   repair the installation.
4. Press **Menu + Start** to return to Ports. You can also hold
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

To update, close the game and install the new ZIP through PortMaster. To
back up or move your saves and settings, copy `memcard/` and
`settings.toml` from `ports/rerac2-user/` with the game closed.
On muOS, PortMaster manages `ROMS/Ports/ReRAC2.sh` and `ports/rerac2/`.
Keep `ports/rerac2-user/` when removing or reinstalling the port. The first
launch of an upgrade copies your existing saves and settings. It can also
import the old game data when the `disc/` folder is empty. Keep the old
installation and its player files until the import completes.

ReRAC2 is an unofficial port. Thanks to the ReRAC contributors and to
Insomniac Games for Going Commando. Component licenses are in `licenses/`.
