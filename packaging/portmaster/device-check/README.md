# ReRAC2 Setup for RG40XX H

1. Leave `rerac2setup.zip` zipped and copy it to SD2's `ports/autoinstall/` folder.
2. Install it through PortMaster with SD2 as the Ports install location.
3. Open **ReRAC2 Setup** from **Ports**. The check completes automatically and
   saves the result, GPU name and driver details in `rerac2setup/log.txt`.

This package runs the native ARM OpenGL ES integer-texture check. It needs no
disc files or additional PortMaster runtime. Gameplay still requires a separate
AArch64 ReRAC2 engine.
