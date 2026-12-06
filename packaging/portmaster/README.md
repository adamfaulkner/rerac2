# ReRAC2 for RG40XX H on muOS

This private PortMaster build targets the RG40XX H with muOS 2601.0 and the
matching Westonpack runtime. Thanks to the ReRAC team and to Insomniac Games
for Going Commando.

1. Set the Ports install location to SD2 and install `rerac2.zip` from SD2's
   `ports/autoinstall/` folder. Install Westonpack through PortMaster's Runtime
   Manager if it is missing.
2. On a computer, run the ReRAC2 extractor against your own supported NTSC-U
   Going Commando ISO. Copy the entire verified extraction, including
   `extract-info.json`, into `rerac2/data/` beside the installed `engine/` folder.
3. Open **ReRAC2** from **Ports**. Press **Menu + Start** to return to muOS.
   Holding **Start + Select** for two seconds also exits. Wait for saves to
   finish before removing the card.

The port keeps `settings.toml` and `memcard/` under `rerac2/` on SD2.
It runs fullscreen at 640×480 with a fixed graphics profile. Session files
and generated shader programs stay in RAM. A failed launch saves a short
`log.txt` on SD2.

| RG40XX H | PlayStation control |
| --- | --- |
| B / A / X / Y | Cross / Circle / Triangle / Square |
| Left stick | Move |
| Right stick | Camera |
| Start / Select | Pause / Map |

[PortMaster installation guide](https://portmaster.games/installation/installing-ports/)
