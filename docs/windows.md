# Windows

`scripts/release-windows.sh` builds `matdesk-windows-x86_64.zip` on Linux, and beside it `matdesk-windows-test.zip`, which tries that program on somebody's Windows computer. It publishes nothing. The first zip and its `.sha256` go into the release, the second never does.

It may run on a later commit than the release, for better notes or a better test. When the tag of the version is there, the program, the library and the examples have to be the same as at the tag, and the zip names that commit.

It needs the targets and a linker once, and tries the program with Wine where that is installed:

```sh
rustup target add x86_64-pc-windows-gnu x86_64-unknown-linux-musl
sudo apt install mingw-w64 wine64
sh scripts/release-windows.sh
```

The program uses only libraries that are part of Windows 10 and 11.

The one supported Windows build is `x86_64-pc-windows-gnu`, made this way. A build with Microsoft's compiler (`msvc`) may work and is not checked.

## Same maps

A graph gives the same files on Windows as on Linux, byte for byte. The engine brings its own sine, powers and the like and never asks the system for them: see [decisions](decisions.md#the-same-result-everywhere).

## Names and paths

`src/files.rs` holds what Windows needs: names of devices such as `aux` are refused, names that differ only in case do not overwrite each other, and paths are shown as `C:/folder/file`. Graphs and tools take `/` between folders on every system.

## What Wine does not show

Wine runs the program but is not Windows. Warnings about an unsigned program, virus scanners, the console, locked files and speed show only on a real computer. The test zip is for that: unpack it, open `matdesk-check.exe`, wait a few minutes. It writes `matdesk-result.txt`, without names or paths, and a picture. An agent runs `matdesk-check.exe --no-questions`. The source is [`examples/windows_check.rs`](../examples/windows_check.rs).
