zeroemu @VERSION@ for Windows: an early preview
===============================================

zeroemu runs Android on your PC's own processor. It is a developer tool, not a
sandbox: don't run apps on it that you wouldn't run on the PC itself.

You need a 64-bit Intel or AMD PC with Windows 10 or 11.

1. Turn on "Windows Hypervisor Platform": press Start, type "Turn Windows features
   on or off", open it, tick Windows Hypervisor Platform, click OK, and restart.
2. In Android Studio's SDK Manager, install the Android Emulator (SDK Tools tab) and
   the Android 16 QPR2 (API 36.1) "Google Play Intel x86_64 Atom System Image" (SDK
   Platforms tab, with Show Package Details ticked).
3. Extract this whole zip to a folder, open zeroemu.exe there, and click New Device.

If something is missing, open a terminal in this folder and run:

    .\zeroemu.exe doctor

It checks each thing zeroemu needs and says how to fix what is missing.

The full guide, with what to do when Windows blocks zeroemu.exe:
https://github.com/zeroemu/zeroemu/blob/main/docs/WINDOWS.md

It has been tried on very few PCs. Please say how it went on yours:
https://github.com/zeroemu/zeroemu/issues
