# Connect Matdesk to an agent on Windows

This is one program for 64-bit Windows 10 and 11 on Intel or AMD. It needs no installation, no Rust, no GPU and no network. The materials in `examples` are there to look at and to try; the program does not need them.

**It is new.** So far it has run only under Wine, a way to run Windows programs on Linux. There it made the same maps as the Linux program, byte for byte. Whether it works on your computer, or what went wrong, is good to know: [GitHub Issues](https://github.com/abdlrhmanmoh/matdesk/issues).

It is a program for agents and has no window. Opening it with a double click only flashes a black one.

## What Windows may say

The program is not signed. Windows may therefore show "Windows protected your PC" when it is opened: it does not know who made it. That is not a find, and no proof that the file is fine either. What you can check is whether you have the file that was released. In PowerShell, in the folder with the zip:

```powershell
certutil -hashfile matdesk-windows-x86_64.zip SHA256
```

The line of letters and digits has to be the one in `matdesk-windows-x86_64.zip.sha256`, which is beside the zip on the [release page](https://github.com/abdlrhmanmoh/matdesk/releases/latest). If it is another one, delete the zip. Leave the protection of Windows and of your antivirus on. If one of them stops the program, leave it stopped and [tell us](https://github.com/abdlrhmanmoh/matdesk/issues) what it said. Everything can also be [built from source](https://github.com/abdlrhmanmoh/matdesk#try-it).

## Connect

An agent that can use a terminal can do this by itself. Tell it "set up Matdesk from this folder, the steps are in CONNECT.md". By hand, in PowerShell:

1. Unpack the zip somewhere permanent:

   ```powershell
   mkdir -Force "$HOME\apps"
   Expand-Archive matdesk-windows-x86_64.zip "$HOME\apps"
   & "$HOME\apps\matdesk\matdesk.exe" --version
   ```

   If PowerShell does not know `Expand-Archive`, right click the zip, choose Extract All and move the folder `matdesk` there.

2. Add it to the agent, in the way of yours:

   ```powershell
   cmd /c claude mcp add --scope user matdesk -- "$HOME\apps\matdesk\matdesk.exe" --mcp    # Claude Code
   cmd /c codex mcp add matdesk -- "$HOME\apps\matdesk\matdesk.exe" --mcp                  # Codex
   ```

   Most others read a JSON file with this in it. Write your full path, with every `\` twice:

   ```json
   {
     "mcpServers": {
       "matdesk": {
         "command": "C:\\Users\\you\\apps\\matdesk\\matdesk.exe",
         "args": ["--mcp"]
       }
     }
   }
   ```

3. Restart the agent. It should list four tools: `find_nodes`, `write_graph`, `look` and `export_maps`. The first call is `find_nodes` with no arguments. It returns the guide, materials to start from and every node.

Materials are kept in `matdesk-materials` in your user folder, and finished maps in `exports` there. For another folder, make it and write its full path after `--mcp`, without a `\` at its end. Matdesk only reads and writes inside that folder. Any `.ttf` font copied into it can be used by `text`, Arabic included. Names in graphs and tools take `/` between folders, also on Windows.

An agent that runs inside WSL is an agent on Linux: give it the Linux program.

## On the command line

```powershell
cd "$HOME\apps\matdesk"
.\matdesk.exe examples\old_brick.matdesk --pbr 2048 2048 "$HOME\old-brick"
```

Windows does not turn `*.glb` into a list of files. To run one graph on a whole folder of models, let PowerShell make the list:

```powershell
.\matdesk.exe my_graph.matdesk --pbr 2048 2048 maps --on (Get-ChildItem models\*.glb).FullName
```

## Update

Close the agent first, because Windows does not replace a program that runs. Unpack the new zip over the old folder, for example with `Expand-Archive -Force`, and start the agent again. Its settings and your materials stay as they are. `matdesk.exe --version` shows which version is in place.

To remove Matdesk, take the entry out of the agent's settings and delete the program's folder. The materials are in a folder of their own.
