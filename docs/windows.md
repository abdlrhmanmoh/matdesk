# Windows

`scripts/release-windows.sh` builds `matdesk-windows-x86_64.zip` on Linux, and beside it `matdesk-windows-test.zip`, which tries that program on somebody's Windows computer. It publishes nothing.

It needs the targets and a linker once, and tries the program with Wine where that is installed:

```sh
rustup target add x86_64-pc-windows-gnu x86_64-unknown-linux-musl
sudo apt install mingw-w64 wine64
sh scripts/release-windows.sh
```

The program uses only libraries that are part of Windows 10 and 11.

## Same maps

A graph gives the same files on Windows as from the released Linux program, byte for byte. Sine, powers and the like come from the system's C library otherwise and differ in the last bits, so the Windows build carries the formulas of the Linux release: [`src/mathlib.rs`](../src/mathlib.rs). This holds for the target above. A build with Microsoft's compiler uses Microsoft's functions and is not checked.

The published Linux program itself is a musl build. `cargo test` on an ordinary Linux uses glibc, and one operation, `runoff`, can grow a difference in the last bit into another way for a drop. With the settings in `tests/frozen/results.txt`, `@WaterPaths ... varied` therefore fails on musl and on Windows; every other row holds.

## Names and paths

`src/files.rs` holds what Windows needs: names of devices such as `aux` are refused, names that differ only in case do not overwrite each other, and paths are shown as `C:/folder/file`. Graphs and tools take `/` between folders on every system.

## What Wine does not show

Wine runs the program but is not Windows. Warnings about an unsigned program, virus scanners, the console, locked files and speed show only on a real computer. The test zip is for that: unpack it, open `matdesk-check.exe`, wait a few minutes. It writes `matdesk-result.txt`, without names or paths, and a picture. An agent runs `matdesk-check.exe --no-questions`. The source is [`examples/windows_check.rs`](../examples/windows_check.rs).
