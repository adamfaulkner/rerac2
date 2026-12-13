# ReRAC2 handheld troubleshooting

Start with the [handheld installation guide](../../packaging/portmaster/player-install.md)
for the supported handheld, firmware, and disc revision.

| What you see | What to do |
| --- | --- |
| ReRAC2 is missing from Ports | Copy the complete `rerac2.zip` to `ports/autoinstall/` on the card PortMaster uses for Ports, open PortMaster, and then return to Ports. |
| PortMaster reports a Westonpack download warning | Check for Westonpack 0.2 in PortMaster's Runtime Manager. Install it there if needed. For a device without internet access, use the [PortMaster offline runtime instructions](https://portmaster.games/installation/runtimes/). |
| ReRAC2 asks for an ISO | Put one plain ISO from your own North American Going Commando PS2 disc, SCUS-97268 revision 2.00, in `ports/rerac2-user/disc/` on the same card. If the message persists, check the extension and finish copying the file before launching again. |
| ReRAC2 rejects the disc | Check the serial and revision. Copy or dump the disc again if the correct image fails verification. ZIP, CHD, and raw BIN files are unsupported. |
| Setup asks for storage or says the Ports card is read-only | Check that the card is mounted and writable. Allow about 9 GiB free before putting the ISO on the card, or 5 GiB free once the ISO is in place. |
| Setup stopped while copying or verifying | Keep the ISO in `disc/` and open ReRAC2 again. Allow several minutes for a fresh copy and verification. |
| Previously installed files are damaged | With the game closed, move `data/` and any `previous-data/` out of `ports/rerac2-user/` to a backup location. Put your ISO back into `disc/` and launch again. Leave `memcard/` and `settings.toml` in the player folder. |
| The game stops unexpectedly | Check for `ports/rerac2-user/log.txt` on the Ports card. When reporting the issue, include the device model, muOS version, PortMaster version, ZIP checksum, disc revision, and the relevant log lines. Keep the ISO, extracted files, and saves private. |

Press **Menu + Start** to return to Ports. Holding **Start + Select** for
two seconds also exits. Let any save finish before removing the card.

Before updating, removing, or reinstalling the port, close the game and
back up `ports/rerac2-user/memcard/` and `ports/rerac2-user/settings.toml`
if present. The `ports/rerac2-user/` folder also holds the verified game data
and the disc inbox. Keep that folder for reinstalling the port.
